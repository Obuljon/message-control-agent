//! Shared, UI-independent contracts for WALL-E.
//!
//! Phase 0 intentionally keeps this crate small. It establishes a stable boundary
//! where normalized identifiers, events, policies and errors can be added without
//! coupling business logic to Tauri or the web frontend.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeMode {
    MockOnly,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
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
            phase: "Phase 0 — Foundation".to_owned(),
            mode: RuntimeMode::MockOnly,
            automation_paused: true,
            active_accounts: 0,
            active_tasks: 0,
            message:
                "Mock-only foundation; no accounts, network calls, or automated sends are enabled."
                    .to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_status_is_fail_closed() {
        let status = RuntimeStatus::default();

        assert_eq!(status.mode, RuntimeMode::MockOnly);
        assert!(status.automation_paused);
        assert_eq!(status.active_accounts, 0);
        assert_eq!(status.active_tasks, 0);
    }
}
