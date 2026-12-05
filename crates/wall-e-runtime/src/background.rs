use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::Duration;

use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackgroundHealth {
    pub active: bool,
    pub ticks: u64,
}

pub struct BackgroundRuntime {
    cancellation: CancellationToken,
    active: Arc<AtomicBool>,
    ticks: Arc<AtomicU64>,
    join: Option<JoinHandle<()>>,
}

impl BackgroundRuntime {
    pub fn start() -> Self {
        Self::start_with_interval(Duration::from_secs(30))
    }

    pub fn start_with_interval(interval: Duration) -> Self {
        let cancellation = CancellationToken::new();
        let active = Arc::new(AtomicBool::new(true));
        let ticks = Arc::new(AtomicU64::new(0));
        let task_token = cancellation.clone();
        let task_active = active.clone();
        let task_ticks = ticks.clone();
        let join = tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = task_token.cancelled() => break,
                    _ = tokio::time::sleep(interval) => { task_ticks.fetch_add(1, Ordering::Relaxed); }
                }
            }
            task_active.store(false, Ordering::Release);
        });
        Self { cancellation, active, ticks, join: Some(join) }
    }

    pub fn health(&self) -> BackgroundHealth {
        BackgroundHealth {
            active: self.active.load(Ordering::Acquire),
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

    #[tokio::test]
    async fn background_runtime_reports_and_joins() {
        let mut runtime = BackgroundRuntime::start_with_interval(Duration::from_secs(60));
        assert!(runtime.health().active);
        runtime.shutdown().await;
        assert!(!runtime.health().active);
    }
}
