use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::{DomainError, DomainResult};

fn validate_id(kind: &'static str, value: &str, max_len: usize) -> DomainResult<()> {
    if value.is_empty() || value.trim().is_empty() {
        return Err(DomainError::InvalidValue { kind, reason: "must not be empty" });
    }
    if value.len() > max_len {
        return Err(DomainError::InvalidValue { kind, reason: "is too long" });
    }
    if value.chars().any(char::is_control) {
        return Err(DomainError::InvalidValue {
            kind,
            reason: "must not contain control characters",
        });
    }
    Ok(())
}

macro_rules! define_id {
    ($name:ident, $kind:literal, $max_len:expr) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> DomainResult<Self> {
                let value = value.into();
                validate_id($kind, &value, $max_len)?;
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(self.as_str())
            }
        }

        impl FromStr for $name {
            type Err = DomainError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::new(value)
            }
        }
    };
}

define_id!(AccountId, "account identifier", 128);
define_id!(ChatId, "chat identifier", 128);
define_id!(ContactId, "contact identifier", 128);
define_id!(MessageId, "message identifier", 128);
define_id!(TaskId, "task identifier", 128);
define_id!(TaskRunId, "task run identifier", 128);
define_id!(ProviderId, "provider identifier", 128);
define_id!(ConsentId, "consent identifier", 128);
define_id!(NotificationId, "notification identifier", 128);
define_id!(IdentityId, "identity identifier", 512);
define_id!(RemoteId, "remote identifier", 512);
define_id!(Cursor, "synchronization cursor", 2048);
define_id!(StreamId, "stream identifier", 128);
define_id!(OutboxId, "outbox identifier", 128);
define_id!(AuditEventId, "audit event identifier", 128);
