use crate::PortResult;
use crate::events::{EventDisposition, InboundEvent, SyncCursor};
use crate::ids::{AccountId, ChatId};
use crate::models::{
    Account, AccountState, AuditEvent, Chat, OutboxItem, Platform, UnifiedMessage,
};
use crate::policy::{ChatPolicy, TargetScope};
pub use crate::scheduler::TaskRepository;
use crate::value_objects::UtcTimestamp;

#[allow(async_fn_in_trait)]
pub trait AccountRepository: Send + Sync {
    async fn insert_account(&self, account: &Account) -> PortResult<()>;
    async fn load_account(&self, account_id: &AccountId) -> PortResult<Option<Account>>;
    async fn list_accounts(&self, platform: Platform) -> PortResult<Vec<Account>>;
    async fn update_account_state(
        &self,
        account_id: &AccountId,
        state: AccountState,
    ) -> PortResult<()>;
    async fn delete_account(&self, account_id: &AccountId) -> PortResult<()>;
}

#[allow(async_fn_in_trait)]
pub trait ChatRepository: Send + Sync {
    async fn insert_chat(&self, chat: &Chat) -> PortResult<()>;
    async fn load_chat(&self, chat_id: &ChatId) -> PortResult<Option<Chat>>;
    async fn list_chats(&self, account_id: &AccountId) -> PortResult<Vec<Chat>>;
}

#[allow(async_fn_in_trait)]
pub trait MessageRepository: Send + Sync {
    async fn insert_message(&self, message: &UnifiedMessage) -> PortResult<()>;
    async fn list_messages(&self, chat_id: &ChatId) -> PortResult<Vec<UnifiedMessage>>;
}

#[allow(async_fn_in_trait)]
pub trait EventRepository: Send + Sync {
    async fn persist_inbound_event(
        &self,
        event: &InboundEvent,
        message: Option<&UnifiedMessage>,
        cursor: Option<&SyncCursor>,
    ) -> PortResult<EventDisposition>;
}

#[allow(async_fn_in_trait)]
pub trait PolicyRepository: Send + Sync {
    async fn upsert_policy(&self, policy: &ChatPolicy) -> PortResult<()>;
    async fn load_policy(&self, target: &TargetScope) -> PortResult<Option<ChatPolicy>>;
}

#[allow(async_fn_in_trait)]
pub trait OutboxRepository: Send + Sync {
    async fn enqueue(&self, item: &OutboxItem) -> PortResult<bool>;
}

#[allow(async_fn_in_trait)]
pub trait AuditRepository: Send + Sync {
    async fn append(&self, event: &AuditEvent) -> PortResult<()>;
}

pub trait Clock: Send + Sync {
    fn now(&self) -> UtcTimestamp;
}
