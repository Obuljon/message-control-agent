use thiserror::Error;
use wall_e_core::policy::ChatPolicy;
use wall_e_core::ports::{EventRepository, OutboxRepository};
use wall_e_core::{DomainError, PortError, PortResult};

use crate::adapter::{AdapterError, AuthorizedSend, MessengerAdapter, SendReceipt};
use wall_e_core::events::EventDisposition;

pub async fn process_incoming<R: EventRepository>(
    repository: &R,
    update: crate::IncomingUpdate,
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
        || request.outbox.account_id != request.account_id
        || request.outbox.chat_id != request.chat_id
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
    PermissionDenied(DomainError),
    #[error("outbound request scope does not match its authorization scope")]
    ScopeMismatch,
    #[error("outbound intent was already enqueued")]
    AlreadyEnqueued,
    #[error("storage failed")]
    Storage(PortError),
    #[error(transparent)]
    Adapter(#[from] AdapterError),
}
