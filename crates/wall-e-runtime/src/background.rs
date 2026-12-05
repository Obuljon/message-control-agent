use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::Duration;

use thiserror::Error;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum BackgroundStartError {
    #[error("background interval must be greater than zero")]
    InvalidInterval,
    #[error("background supervisor is already running")]
    AlreadyRunning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackgroundHealth {
    pub active: bool,
    pub ready: bool,
    pub ticks: u64,
}

pub struct BackgroundRuntime {
    cancellation: CancellationToken,
    active: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    ticks: Arc<AtomicU64>,
    join: Option<JoinHandle<()>>,
}

impl BackgroundRuntime {
    pub fn start_with_handle(
        handle: &tokio::runtime::Handle,
    ) -> Result<Self, BackgroundStartError> {
        Self::start_with_interval(handle, Duration::from_secs(30))
    }

    pub fn start_with_interval(
        handle: &tokio::runtime::Handle,
        interval: Duration,
    ) -> Result<Self, BackgroundStartError> {
        if interval.is_zero() {
            return Err(BackgroundStartError::InvalidInterval);
        }
        let cancellation = CancellationToken::new();
        let active = Arc::new(AtomicBool::new(false));
        let ready = Arc::new(AtomicBool::new(false));
        let ticks = Arc::new(AtomicU64::new(0));
        let task_token = cancellation.clone();
        let task_active = active.clone();
        let task_ready = ready.clone();
        let task_ticks = ticks.clone();
        let join = handle.spawn(async move {
            task_ready.store(true, Ordering::Release);
            task_active.store(true, Ordering::Release);
            loop {
                tokio::select! {
                    _ = task_token.cancelled() => break,
                    _ = tokio::time::sleep(interval) => { task_ticks.fetch_add(1, Ordering::Relaxed); }
                }
            }
            task_active.store(false, Ordering::Release);
            task_ready.store(false, Ordering::Release);
        });
        Ok(Self { cancellation, active, ready, ticks, join: Some(join) })
    }

    pub fn health(&self) -> BackgroundHealth {
        BackgroundHealth {
            active: self.active.load(Ordering::Acquire),
            ready: self.ready.load(Ordering::Acquire),
            ticks: self.ticks.load(Ordering::Relaxed),
        }
    }

    pub async fn shutdown(&mut self) {
        self.cancellation.cancel();
        if let Some(join) = self.join.take() {
            let _ = join.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_outside_tokio_context_uses_the_injected_runtime() {
        let executor = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let handle = executor.handle().clone();
        let mut runtime = BackgroundRuntime::start_with_interval(&handle, Duration::from_secs(60))
            .expect("a valid injected runtime handle starts the supervisor");

        executor.block_on(async {
            tokio::task::yield_now().await;
            assert!(runtime.health().ready);
            assert!(runtime.health().active);
            runtime.shutdown().await;
        });
        assert!(!runtime.health().active);
    }

    #[tokio::test]
    async fn background_runtime_reports_and_joins() {
        let handle = tokio::runtime::Handle::current();
        let mut runtime =
            BackgroundRuntime::start_with_interval(&handle, Duration::from_secs(60)).unwrap();
        tokio::task::yield_now().await;
        assert!(runtime.health().ready);
        assert!(runtime.health().active);
        runtime.shutdown().await;
        assert!(!runtime.health().active);
    }

    #[tokio::test]
    async fn cancellation_and_repeated_shutdown_are_safe() {
        let handle = tokio::runtime::Handle::current();
        let mut runtime = BackgroundRuntime::start_with_handle(&handle).unwrap();
        runtime.shutdown().await;
        runtime.shutdown().await;
        assert!(!runtime.health().active);
        assert!(!runtime.health().ready);
    }

    #[tokio::test]
    async fn invalid_startup_configuration_fails_before_task_creation() {
        let handle = tokio::runtime::Handle::current();
        assert!(matches!(
            BackgroundRuntime::start_with_interval(&handle, Duration::ZERO),
            Err(BackgroundStartError::InvalidInterval)
        ));
    }
}
