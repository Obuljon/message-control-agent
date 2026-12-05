use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ids::{AccountId, ChatId, Cursor, RemoteId, StreamId};
use crate::models::UnifiedMessage;
use crate::value_objects::UtcTimestamp;
use crate::{DomainError, DomainResult};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboundEvent {
    pub account_id: AccountId,
    pub remote_event_id: RemoteId,
    pub normalized_payload: Value,
    pub received_at: UtcTimestamp,
}

impl InboundEvent {
    pub fn validate(&self) -> DomainResult<()> {
        let serialized = serde_json::to_vec(&self.normalized_payload).map_err(|_| {
            DomainError::InvalidValue {
                kind: "normalized event payload",
                reason: "must be serializable JSON",
            }
        })?;
        if serialized.len() > 65_536 {
            return Err(DomainError::InvalidValue {
                kind: "normalized event payload",
                reason: "exceeds the 65536 byte limit",
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncCursor {
    pub account_id: AccountId,
    pub stream: StreamId,
    pub cursor: Cursor,
    pub updated_at: UtcTimestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventDisposition {
    Inserted,
    Duplicate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundMessageRecord {
    pub event: InboundEvent,
    pub chat_id: ChatId,
    pub message: Option<UnifiedMessage>,
    pub cursor: Option<SyncCursor>,
}
