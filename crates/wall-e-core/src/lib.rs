//! Shared, UI-independent contracts for WALL-E.
//!
//! UI-independent domain contracts for WALL-E.

pub mod error;
pub mod events;
pub mod ids;
pub mod models;
pub mod policy;
pub mod ports;
pub mod value_objects;

pub use error::{DomainError, DomainResult, PortError, PortResult};
pub use events::{EventDisposition, InboundEvent, InboundMessageRecord, SyncCursor};
pub use ids::*;
pub use models::*;
pub use policy::*;
pub use value_objects::{DisplayName, MessageBody, TimeZoneId, UtcTimestamp};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeMode {
    MockOnly,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct RuntimeStatus {
    pub phase: String,
    pub mode: RuntimeMode,
    pub automation_paused: bool,
    pub active_accounts: u32,
    pub active_tasks: u32,
    pub message: String,
}

impl Default for RuntimeStatus {
    fn default() -> Self {
        Self {
            phase: "Phase 1 — Core and storage".to_owned(),
            mode: RuntimeMode::MockOnly,
            automation_paused: true,
            active_accounts: 0,
            active_tasks: 0,
            message: "Core and storage are implemented with synthetic tests only; no live integrations are enabled.".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_status_remains_fail_closed() {
        let status = RuntimeStatus::default();

        assert_eq!(status.mode, RuntimeMode::MockOnly);
        assert!(status.automation_paused);
        assert_eq!(status.active_accounts, 0);
        assert_eq!(status.active_tasks, 0);
    }
}
