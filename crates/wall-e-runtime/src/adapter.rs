use thiserror::Error;
use wall_e_core::OutboxItem;
use wall_e_core::events::{InboundEvent, SyncCursor};
use wall_e_core::ids::{AccountId, ChatId, Cursor, IdentityId};
use wall_e_core::models::{Platform, RemoteTarget, UnifiedMessage};
use wall_e_core::policy::PermissionRequest;
use wall_e_core::value_objects::MessageBody;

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

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AdapterError {
    #[error("adapter is not registered for {0:?}")]
    UnsupportedPlatform(Platform),
    #[error("adapter capability is not available: {0}")]
    UnsupportedCapability(&'static str),
    #[error("invalid connection transition: {from:?} -> {to:?}")]
    InvalidTransition { from: crate::ConnectionState, to: crate::ConnectionState },
    #[error("adapter requires authorization")]
    AuthRequired,
    #[error("adapter was cancelled")]
    Cancelled,
    #[error("adapter queue is full")]
    QueueFull,
    #[error("adapter request was rate limited")]
    RateLimited { retry_after_seconds: Option<u64> },
    #[error("adapter network request failed")]
    Network,
    #[error("adapter response was invalid")]
    InvalidResponse,
    #[error("adapter permission was denied")]
    PermissionDenied,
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
    pub remote_target: RemoteTarget,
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
    async fn connect(&self, account_id: &AccountId)
    -> Result<crate::ConnectionState, AdapterError>;
    async fn disconnect(&self, account_id: &AccountId) -> Result<(), AdapterError>;
    async fn poll_updates(
        &self,
        account_id: &AccountId,
        cursor: Option<&Cursor>,
    ) -> Result<Vec<IncomingUpdate>, AdapterError>;
    async fn send_text(&self, request: &AuthorizedSend) -> Result<SendReceipt, AdapterError>;
}
