use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use crate::{
    AdapterCapabilities, AdapterError, AuthorizedSend, ConnectionState, IncomingUpdate,
    MessengerAdapter, SendReceipt,
};
use wall_e_core::ids::{AccountId, Cursor};
use wall_e_core::models::Platform;

#[derive(Clone)]
pub struct MockMessengerAdapter {
    updates: Arc<Mutex<VecDeque<IncomingUpdate>>>,
    sent: Arc<Mutex<Vec<AuthorizedSend>>>,
}

impl Default for MockMessengerAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl MockMessengerAdapter {
    pub fn new() -> Self {
        Self { updates: Arc::default(), sent: Arc::default() }
    }

    pub fn enqueue_update(&self, update: IncomingUpdate) {
        self.updates.lock().expect("mock update lock is not poisoned").push_back(update);
    }

    pub fn sent(&self) -> Vec<AuthorizedSend> {
        self.sent.lock().expect("mock sent lock is not poisoned").clone()
    }
}

#[async_trait::async_trait]
impl MessengerAdapter for MockMessengerAdapter {
    fn platform(&self) -> Platform {
        Platform::Mock
    }

    fn capabilities(&self) -> AdapterCapabilities {
        AdapterCapabilities { receive_updates: true, send_text: true, list_chats: true }
    }

    async fn connect(&self, _account_id: &AccountId) -> Result<ConnectionState, AdapterError> {
        Ok(ConnectionState::Connected)
    }

    async fn disconnect(&self, _account_id: &AccountId) -> Result<(), AdapterError> {
        Ok(())
    }

    async fn poll_updates(
        &self,
        account_id: &AccountId,
        _cursor: Option<&Cursor>,
    ) -> Result<Vec<IncomingUpdate>, AdapterError> {
        let mut updates = self.updates.lock().expect("mock update lock is not poisoned");
        let mut result = Vec::new();
        let count = updates.len();
        for _ in 0..count {
            if let Some(update) = updates.pop_front() {
                if update.event.account_id == *account_id {
                    result.push(update);
                } else {
                    updates.push_back(update);
                }
            }
        }
        Ok(result)
    }

    async fn send_text(&self, request: &AuthorizedSend) -> Result<SendReceipt, AdapterError> {
        self.sent.lock().expect("mock sent lock is not poisoned").push(request.clone());
        Ok(SendReceipt::Accepted)
    }
}
