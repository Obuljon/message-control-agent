use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use wall_e_core::ids::AccountId;
use wall_e_core::models::Platform;

use crate::{AdapterError, MessengerAdapter};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    AuthRequired,
    RateLimited,
    Failed,
    Stopping,
}

impl ConnectionState {
    pub fn transition(self, next: Self) -> Result<Self, AdapterError> {
        let allowed = matches!(
            (self, next),
            (Self::Disconnected, Self::Connecting)
                | (Self::Connecting, Self::Connected)
                | (Self::Connecting, Self::AuthRequired)
                | (Self::Connecting, Self::Failed)
                | (Self::Connected, Self::RateLimited)
                | (Self::Connected, Self::Stopping)
                | (Self::RateLimited, Self::Connected)
                | (Self::RateLimited, Self::Stopping)
                | (Self::AuthRequired, Self::Connecting)
                | (Self::AuthRequired, Self::Stopping)
                | (Self::Failed, Self::Connecting)
                | (Self::Failed, Self::Stopping)
                | (Self::Stopping, Self::Disconnected)
        );
        allowed.then_some(next).ok_or(AdapterError::InvalidTransition { from: self, to: next })
    }
}

#[derive(Clone, Default)]
pub struct AdapterRegistry {
    adapters: Arc<Mutex<BTreeMap<Platform, Arc<dyn MessengerAdapter>>>>,
}

impl AdapterRegistry {
    pub fn register(&self, adapter: Arc<dyn MessengerAdapter>) -> Result<(), AdapterError> {
        let platform = adapter.platform();
        if platform == Platform::Unknown {
            return Err(AdapterError::UnsupportedPlatform(platform));
        }
        let mut adapters = self.adapters.lock().expect("adapter registry lock is not poisoned");
        if adapters.contains_key(&platform) {
            return Err(AdapterError::Failure);
        }
        adapters.insert(platform, adapter);
        Ok(())
    }

    pub fn get(&self, platform: Platform) -> Result<Arc<dyn MessengerAdapter>, AdapterError> {
        self.adapters
            .lock()
            .expect("adapter registry lock is not poisoned")
            .get(&platform)
            .cloned()
            .ok_or(AdapterError::UnsupportedPlatform(platform))
    }
}

#[derive(Clone, Default)]
pub struct ConnectionManager {
    registry: AdapterRegistry,
    states: Arc<Mutex<BTreeMap<AccountId, ConnectionState>>>,
}

impl ConnectionManager {
    pub fn new(registry: AdapterRegistry) -> Self {
        Self { registry, states: Arc::default() }
    }

    pub async fn connect(
        &self,
        account_id: &AccountId,
        platform: Platform,
    ) -> Result<ConnectionState, AdapterError> {
        let adapter = self.registry.get(platform)?;
        self.state(account_id).transition(ConnectionState::Connecting)?;
        self.set_state(account_id.clone(), ConnectionState::Connecting);
        match adapter.connect(account_id).await {
            Ok(next) => {
                self.set_state(account_id.clone(), next);
                Ok(next)
            }
            Err(error @ AdapterError::AuthRequired) => {
                self.set_state(account_id.clone(), ConnectionState::AuthRequired);
                Err(error)
            }
            Err(error) => {
                self.set_state(account_id.clone(), ConnectionState::Failed);
                Err(error)
            }
        }
    }

    pub async fn disconnect(
        &self,
        account_id: &AccountId,
        platform: Platform,
    ) -> Result<(), AdapterError> {
        let adapter = self.registry.get(platform)?;
        self.state(account_id).transition(ConnectionState::Stopping)?;
        self.set_state(account_id.clone(), ConnectionState::Stopping);
        match adapter.disconnect(account_id).await {
            Ok(()) => {
                self.set_state(account_id.clone(), ConnectionState::Disconnected);
                Ok(())
            }
            Err(error) => {
                self.set_state(account_id.clone(), ConnectionState::Failed);
                Err(error)
            }
        }
    }

    pub fn state(&self, account_id: &AccountId) -> ConnectionState {
        self.states
            .lock()
            .expect("connection state lock is not poisoned")
            .get(account_id)
            .copied()
            .unwrap_or(ConnectionState::Disconnected)
    }

    fn set_state(&self, account_id: AccountId, state: ConnectionState) {
        self.states
            .lock()
            .expect("connection state lock is not poisoned")
            .insert(account_id, state);
    }
}
