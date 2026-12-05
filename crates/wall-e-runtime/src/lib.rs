//! Runtime boundary for scheduling, permissions, storage and adapters.
//!
//! Phase 0 exposes only a fail-closed mock status. Later phases will add those
//! concerns behind traits so the Tauri shell remains a presentation boundary.

use wall_e_core::RuntimeStatus;

#[derive(Debug, Default)]
pub struct RuntimeService {
    status: RuntimeStatus,
}

impl RuntimeService {
    pub fn status(&self) -> RuntimeStatus {
        self.status.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_starts_in_mock_only_mode() {
        let service = RuntimeService::default();

        assert!(service.status().automation_paused);
        assert_eq!(service.status().active_accounts, 0);
    }
}
