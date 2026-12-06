//! Tokio runtime orchestration for the mock-first messenger engine.

mod adapter;
mod background;
mod connection;
mod lifecycle;
mod outbound;
mod scheduler;
mod supervisor;

pub mod mock;

pub use adapter::{
    AdapterCapabilities, AdapterError, AuthorizedSend, IncomingUpdate, MessengerAdapter,
    SUPPORTED_PLATFORMS, SendReceipt,
};
pub use background::{BackgroundHealth, BackgroundRuntime, BackgroundStartError};
pub use connection::{AdapterRegistry, ConnectionManager, ConnectionState};
pub use lifecycle::{
    AutomationGate, LifecycleController, LifecycleError, RuntimeSettings, RuntimeState,
};
pub use outbound::{SendError, process_incoming, send_authorized};
pub use scheduler::{
    RepositorySlot, SchedulerClock, SystemClock, TaskActionExecutor, TaskExecutionError,
    TaskScheduler,
};
pub use supervisor::RuntimeSupervisor;

#[derive(Debug, Default)]
pub struct RuntimeService {
    controller: LifecycleController,
}

impl RuntimeService {
    pub fn status(&self) -> wall_e_core::RuntimeStatus {
        self.controller.status()
    }
    pub fn execution_gate(&self) -> std::sync::Arc<AutomationGate> {
        self.controller.execution_gate()
    }
    pub fn settings(&self) -> RuntimeSettings {
        self.controller.settings()
    }
    pub fn set_settings(&mut self, settings: RuntimeSettings) {
        self.controller.set_settings(settings);
    }
    pub fn set_background_active(&mut self, active: bool) {
        self.controller.set_background_active(active);
    }
    pub fn pause(&mut self) -> Result<(), LifecycleError> {
        self.controller.pause()
    }
    pub fn resume(&mut self) -> Result<(), LifecycleError> {
        self.controller.resume()
    }
    pub fn emergency_stop(&mut self) {
        self.controller.emergency_stop();
    }
    pub fn reset_emergency_stop(&mut self) -> Result<(), LifecycleError> {
        self.controller.reset_emergency_stop()
    }
    pub fn begin_shutdown(&mut self) {
        self.controller.begin_shutdown();
    }
    pub fn finish_shutdown(&mut self) {
        self.controller.finish_shutdown();
    }
}

#[cfg(test)]
mod tests;
