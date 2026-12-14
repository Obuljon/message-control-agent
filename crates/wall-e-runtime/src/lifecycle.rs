use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use serde::{Deserialize, Serialize};
use wall_e_core::RuntimeStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeState {
    Running,
    Paused,
    EmergencyStopped,
    ShuttingDown,
    Stopped,
    Failed,
}

impl RuntimeState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Paused => "paused",
            Self::EmergencyStopped => "emergency_stopped",
            Self::ShuttingDown => "shutting_down",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeSettings {
    pub autostart_enabled: bool,
    pub close_to_tray: bool,
    pub notifications_enabled: bool,
    /// Global shortcut that opens the assistant (ADR-0039); empty = off.
    #[serde(default = "default_assistant_shortcut")]
    pub assistant_shortcut: String,
}

pub const DEFAULT_ASSISTANT_SHORTCUT: &str = "Ctrl+Space";

fn default_assistant_shortcut() -> String {
    DEFAULT_ASSISTANT_SHORTCUT.to_owned()
}

#[derive(Debug, Default)]
pub struct AutomationGate {
    paused: AtomicBool,
    emergency_stop: AtomicBool,
    shutting_down: AtomicBool,
}

impl AutomationGate {
    pub fn permits_execution(&self) -> bool {
        !self.paused.load(Ordering::Acquire)
            && !self.emergency_stop.load(Ordering::Acquire)
            && !self.shutting_down.load(Ordering::Acquire)
    }

    fn set_state(&self, state: RuntimeState) {
        self.paused.store(state != RuntimeState::Running, Ordering::Release);
        self.emergency_stop.store(state == RuntimeState::EmergencyStopped, Ordering::Release);
        self.shutting_down.store(
            state == RuntimeState::ShuttingDown || state == RuntimeState::Stopped,
            Ordering::Release,
        );
    }
}

impl Default for RuntimeSettings {
    fn default() -> Self {
        Self {
            autostart_enabled: false,
            close_to_tray: true,
            notifications_enabled: true,
            assistant_shortcut: default_assistant_shortcut(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LifecycleController {
    state: RuntimeState,
    settings: RuntimeSettings,
    background_active: bool,
    gate: Arc<AutomationGate>,
}

impl Default for LifecycleController {
    fn default() -> Self {
        Self {
            state: RuntimeState::Running,
            settings: RuntimeSettings::default(),
            background_active: false,
            gate: Arc::new(AutomationGate::default()),
        }
    }
}

impl LifecycleController {
    pub fn state(&self) -> RuntimeState {
        self.state
    }
    pub fn settings(&self) -> RuntimeSettings {
        self.settings.clone()
    }
    pub fn set_settings(&mut self, settings: RuntimeSettings) {
        self.settings = settings;
    }
    pub fn set_background_active(&mut self, active: bool) {
        self.background_active = active;
    }

    pub fn execution_gate(&self) -> Arc<AutomationGate> {
        self.gate.clone()
    }

    pub fn pause(&mut self) -> Result<(), LifecycleError> {
        if self.state == RuntimeState::EmergencyStopped || self.state == RuntimeState::ShuttingDown
        {
            return Err(LifecycleError::Unavailable);
        }
        self.state = RuntimeState::Paused;
        self.gate.set_state(self.state);
        Ok(())
    }

    pub fn resume(&mut self) -> Result<(), LifecycleError> {
        if self.state == RuntimeState::EmergencyStopped || self.state == RuntimeState::ShuttingDown
        {
            return Err(LifecycleError::Unavailable);
        }
        self.state = RuntimeState::Running;
        self.gate.set_state(self.state);
        Ok(())
    }

    pub fn emergency_stop(&mut self) {
        self.state = RuntimeState::EmergencyStopped;
        self.gate.set_state(self.state);
    }

    pub fn reset_emergency_stop(&mut self) -> Result<(), LifecycleError> {
        if self.state != RuntimeState::EmergencyStopped {
            return Err(LifecycleError::Unavailable);
        }
        self.state = RuntimeState::Paused;
        self.gate.set_state(self.state);
        Ok(())
    }

    pub fn begin_shutdown(&mut self) {
        self.state = RuntimeState::ShuttingDown;
        self.gate.set_state(self.state);
    }

    pub fn finish_shutdown(&mut self) {
        self.state = RuntimeState::Stopped;
        self.background_active = false;
        self.gate.set_state(self.state);
    }

    pub fn status(&self) -> RuntimeStatus {
        RuntimeStatus {
            phase: "Phase 3 — Always Active runtime".to_owned(),
            mode: wall_e_core::RuntimeMode::MockOnly,
            runtime_state: self.state.as_str().to_owned(),
            automation_paused: !matches!(self.state, RuntimeState::Running),
            emergency_stop: self.state == RuntimeState::EmergencyStopped,
            background_active: self.background_active,
            autostart_enabled: self.settings.autostart_enabled,
            close_to_tray: self.settings.close_to_tray,
            notifications_enabled: self.settings.notifications_enabled,
            active_accounts: 0,
            active_tasks: 0,
            message:
                "Background runtime is mock-only; no live integrations or AI calls are enabled."
                    .to_owned(),
        }
    }
}

#[derive(Debug, thiserror::Error, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleError {
    #[error("runtime is not available for this operation")]
    Unavailable,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emergency_stop_latches_until_explicit_reset() {
        let mut controller = LifecycleController::default();
        let gate = controller.execution_gate();
        assert!(gate.permits_execution());
        controller.emergency_stop();
        assert!(!gate.permits_execution());
        assert!(controller.resume().is_err());
        controller.reset_emergency_stop().unwrap();
        assert_eq!(controller.state(), RuntimeState::Paused);
        assert!(!gate.permits_execution());
        controller.resume().unwrap();
        assert!(gate.permits_execution());
    }

    #[test]
    fn settings_default_to_opt_in_autostart_and_safe_runtime_options() {
        let settings = RuntimeSettings::default();
        assert!(!settings.autostart_enabled);
        assert!(settings.close_to_tray);
        assert!(settings.notifications_enabled);
    }
}
