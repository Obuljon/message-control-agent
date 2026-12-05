use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ids::{
    AccountId, ChatId, ConsentId, ContactId, IdentityId, MessageId, ProviderId, RemoteId, TaskId,
    TaskRunId,
};
use crate::value_objects::{DisplayName, MessageBody, TimeZoneId, UtcTimestamp};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Max,
    Telegram,
    Whatsapp,
    Instagram,
    Viber,
    Mock,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    Bot,
    Business,
    Personal,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountState {
    Disconnected,
    Connected,
    AuthRequired,
    Blocked,
    Revoked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatKind {
    Direct,
    Group,
    Channel,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub inbound_updates: bool,
    pub outbound_text: bool,
    pub permitted_history: bool,
    pub ai_processing: bool,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            inbound_updates: false,
            outbound_text: false,
            permitted_history: false,
            ai_processing: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: AccountId,
    pub platform: Platform,
    pub account_kind: AccountKind,
    pub remote_id: RemoteId,
    pub credential_ref: Option<String>,
    pub state: AccountState,
    pub capabilities: Capabilities,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chat {
    pub id: ChatId,
    pub account_id: AccountId,
    pub remote_chat_id: RemoteId,
    pub title: DisplayName,
    pub kind: ChatKind,
    pub updated_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    pub id: ContactId,
    pub display_name: DisplayName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactIdentity {
    pub contact_id: ContactId,
    pub account_id: AccountId,
    pub remote_user_id: IdentityId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageDirection {
    Inbound,
    Outbound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageOrigin {
    Manual,
    Ai,
    Task,
    Remote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryState {
    Pending,
    Sent,
    Delivered,
    Failed,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedMessage {
    pub id: MessageId,
    pub account_id: AccountId,
    pub chat_id: ChatId,
    pub remote_message_id: Option<RemoteId>,
    pub sender_identity: IdentityId,
    pub recipient_identity: Option<IdentityId>,
    pub body: MessageBody,
    pub direction: MessageDirection,
    pub source_timestamp: UtcTimestamp,
    pub local_received_at: UtcTimestamp,
    pub reply_to_remote_id: Option<RemoteId>,
    pub origin: MessageOrigin,
    pub delivery_state: DeliveryState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsentPurpose {
    Automation,
    AiProcessing,
    Notification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsentStatus {
    Pending,
    Granted,
    Revoked,
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Consent {
    pub id: ConsentId,
    pub subject: IdentityId,
    pub purpose: ConsentPurpose,
    pub status: ConsentStatus,
    pub evidence_ref: Option<String>,
    pub granted_at: Option<UtcTimestamp>,
    pub revoked_at: Option<UtcTimestamp>,
    pub expires_at: Option<UtcTimestamp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Draft,
    Enabled,
    Paused,
    Cancelled,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskDefinition {
    pub id: TaskId,
    pub schema_version: u32,
    pub name: DisplayName,
    pub account_id: AccountId,
    pub chat_id: ChatId,
    pub definition: Value,
    pub state: TaskState,
    pub timezone: TimeZoneId,
    pub next_due_at: Option<UtcTimestamp>,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRun {
    pub id: TaskRunId,
    pub task_id: TaskId,
    pub scheduled_at: UtcTimestamp,
    pub state: String,
    pub attempt: u32,
    pub target_snapshot: Value,
    pub correlation: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provider {
    pub id: ProviderId,
    pub provider_type: String,
    pub endpoint: Option<String>,
    pub model: Option<String>,
    pub credential_ref: Option<String>,
    pub limits: BTreeMap<String, u64>,
    pub enabled: bool,
}
