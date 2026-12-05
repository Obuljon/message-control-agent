//! Runtime orchestration for the mock-first messenger engine.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use thiserror::Error;
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use wall_e_core::events::{EventDisposition, InboundEvent, SyncCursor};
use wall_e_core::ids::{AccountId, Cursor, IdentityId};
use wall_e_core::models::{Platform, UnifiedMessage};
use wall_e_core::policy::{ChatPolicy, PermissionRequest};
use wall_e_core::ports::{EventRepository, OutboxRepository};
use wall_e_core::value_objects::MessageBody;
use wall_e_core::{ChatId, OutboxItem, PortError, PortResult};

pub mod mock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdapterCapabilities {
    pub receive_updates: bool,
    pub send_text: bool,
    pub list_chats: bool,
}

impl AdapterCapabilities {
    pub const fn denied() -> Self {
        Self { receive_updates: false, send_text: false, list_chats: false }
    }
}

pub const SUPPORTED_PLATFORMS: [Platform; 6] = [
    Platform::Telegram,
    Platform::Whatsapp,
    Platform::Instagram,
    Platform::Viber,
    Platform::Max,
    Platform::Mock,
];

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

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AdapterError {
    #[error("adapter is not registered for {0:?}")]
    UnsupportedPlatform(Platform),
    #[error("adapter capability is not available: {0}")]
    UnsupportedCapability(&'static str),
    #[error("invalid connection transition: {from:?} -> {to:?}")]
    InvalidTransition { from: ConnectionState, to: ConnectionState },
    #[error("adapter requires authorization")]
    AuthRequired,
    #[error("adapter was cancelled")]
    Cancelled,
    #[error("adapter queue is full")]
    QueueFull,
    #[error("delivery outcome is unknown; resend is unsafe")]
    UnknownDelivery,
    #[error("adapter failure")]
    Failure,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingUpdate {
    pub event: InboundEvent,
    pub message: Option<UnifiedMessage>,
    pub cursor: Option<SyncCursor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizedSend {
    pub account_id: AccountId,
    pub chat_id: ChatId,
    pub recipient_id: IdentityId,
    pub body: MessageBody,
    pub outbox: OutboxItem,
    pub permission: PermissionRequest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendReceipt {
    Accepted,
    UnknownDelivery,
}

#[async_trait::async_trait]
pub trait MessengerAdapter: Send + Sync {
    fn platform(&self) -> Platform;
    fn capabilities(&self) -> AdapterCapabilities;
    async fn connect(&self, account_id: &AccountId) -> Result<ConnectionState, AdapterError>;
    async fn disconnect(&self, account_id: &AccountId) -> Result<(), AdapterError>;
    async fn poll_updates(
        &self,
        account_id: &AccountId,
        cursor: Option<&Cursor>,
    ) -> Result<Vec<IncomingUpdate>, AdapterError>;
    async fn send_text(&self, request: &AuthorizedSend) -> Result<SendReceipt, AdapterError>;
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
        let current = self.state(account_id);
        current.transition(ConnectionState::Connecting)?;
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
        let current = self.state(account_id);
        current.transition(ConnectionState::Stopping)?;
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

pub struct RuntimeSupervisor {
    cancellation: CancellationToken,
    inbound_tx: mpsc::Sender<IncomingUpdate>,
    tasks: JoinSet<Result<(), AdapterError>>,
}

impl RuntimeSupervisor {
    pub fn new(queue_capacity: usize) -> (Self, mpsc::Receiver<IncomingUpdate>) {
        let (inbound_tx, inbound_rx) = mpsc::channel(queue_capacity);
        (
            Self { cancellation: CancellationToken::new(), inbound_tx, tasks: JoinSet::new() },
            inbound_rx,
        )
    }

    pub fn spawn_poll_loop(&mut self, adapter: Arc<dyn MessengerAdapter>, account_id: AccountId) {
        let cancellation = self.cancellation.child_token();
        let sender = self.inbound_tx.clone();
        self.tasks.spawn(async move {
            if !adapter.capabilities().receive_updates {
                return Err(AdapterError::UnsupportedCapability("receive_updates"));
            }
            let mut cursor = None;
            loop {
                let updates = tokio::select! {
                    _ = cancellation.cancelled() => return Ok(()),
                    result = adapter.poll_updates(&account_id, cursor.as_ref()) => result?,
                };
                for update in updates {
                    if let Some(next_cursor) = update.cursor.as_ref() {
                        cursor = Some(next_cursor.cursor.clone());
                    }
                    sender.try_send(update).map_err(|error| match error {
                        mpsc::error::TrySendError::Full(_) => AdapterError::QueueFull,
                        mpsc::error::TrySendError::Closed(_) => AdapterError::Cancelled,
                    })?;
                }
                tokio::select! {
                    _ = cancellation.cancelled() => return Ok(()),
                    _ = tokio::time::sleep(Duration::from_millis(10)) => {}
                }
            }
        });
    }

    pub async fn shutdown(mut self) -> Result<(), AdapterError> {
        self.cancellation.cancel();
        while let Some(result) = self.tasks.join_next().await {
            result.map_err(|_| AdapterError::Failure)??;
        }
        Ok(())
    }
}

pub async fn process_incoming<R: EventRepository>(
    repository: &R,
    update: IncomingUpdate,
) -> PortResult<EventDisposition> {
    repository
        .persist_inbound_event(&update.event, update.message.as_ref(), update.cursor.as_ref())
        .await
}

pub async fn send_authorized<O: OutboxRepository>(
    outbox: &O,
    adapter: &dyn MessengerAdapter,
    policy: &ChatPolicy,
    request: &AuthorizedSend,
) -> Result<SendReceipt, SendError> {
    if request.permission.target.account_id != request.account_id
        || request.permission.target.chat_id != request.chat_id
        || request.permission.target.recipient_id != request.recipient_id
    {
        return Err(SendError::ScopeMismatch);
    }
    policy.authorize(&request.permission).map_err(SendError::PermissionDenied)?;
    if !adapter.capabilities().send_text {
        return Err(SendError::Adapter(AdapterError::UnsupportedCapability("send_text")));
    }
    if !outbox.enqueue(&request.outbox).await.map_err(SendError::Storage)? {
        return Err(SendError::AlreadyEnqueued);
    }
    adapter.send_text(request).await.map_err(SendError::Adapter)
}

#[derive(Debug, Error)]
pub enum SendError {
    #[error("permission denied")]
    PermissionDenied(wall_e_core::DomainError),
    #[error("outbound request scope does not match its authorization scope")]
    ScopeMismatch,
    #[error("outbound intent was already enqueued")]
    AlreadyEnqueued,
    #[error("storage failed")]
    Storage(PortError),
    #[error(transparent)]
    Adapter(#[from] AdapterError),
}

#[derive(Debug, Default)]
pub struct RuntimeService {
    status: wall_e_core::RuntimeStatus,
}

impl RuntimeService {
    pub fn status(&self) -> wall_e_core::RuntimeStatus {
        self.status.clone()
    }
}

#[cfg(test)]
mod tests;
