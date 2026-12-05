//! Tokio runtime orchestration for the mock-first messenger engine.

mod adapter;
mod connection;
mod outbound;
mod supervisor;

pub mod mock;

pub use adapter::{
    AdapterCapabilities, AdapterError, AuthorizedSend, IncomingUpdate, MessengerAdapter,
    SUPPORTED_PLATFORMS, SendReceipt,
};
pub use connection::{AdapterRegistry, ConnectionManager, ConnectionState};
pub use outbound::{SendError, process_incoming, send_authorized};
pub use supervisor::RuntimeSupervisor;

#[derive(Debug, Default)]
pub struct RuntimeService {
    status: wall_e_core::RuntimeStatus,
}

impl RuntimeService {
    pub fn status(&self) -> wall_e_core::RuntimeStatus {
        self.status.clone()
    }
}

#[cfg(test)]
mod tests;
