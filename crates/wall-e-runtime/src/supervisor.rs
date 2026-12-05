use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use wall_e_core::ids::AccountId;

use crate::{AdapterError, IncomingUpdate, MessengerAdapter};

pub struct RuntimeSupervisor {
    cancellation: CancellationToken,
    inbound_tx: mpsc::Sender<IncomingUpdate>,
    tasks: JoinSet<Result<(), AdapterError>>,
}

impl RuntimeSupervisor {
    pub fn new(queue_capacity: usize) -> (Self, mpsc::Receiver<IncomingUpdate>) {
        let (inbound_tx, inbound_rx) = mpsc::channel(queue_capacity);
        (
            Self { cancellation: CancellationToken::new(), inbound_tx, tasks: JoinSet::new() },
            inbound_rx,
        )
    }

    pub fn spawn_poll_loop(&mut self, adapter: Arc<dyn MessengerAdapter>, account_id: AccountId) {
        let cancellation = self.cancellation.child_token();
        let sender = self.inbound_tx.clone();
        self.tasks.spawn(async move {
            if !adapter.capabilities().receive_updates {
                return Err(AdapterError::UnsupportedCapability("receive_updates"));
            }
            let mut cursor = None;
            loop {
                let updates = tokio::select! {
                    _ = cancellation.cancelled() => return Ok(()),
                    result = adapter.poll_updates(&account_id, cursor.as_ref()) => result?,
                };
                for update in updates {
                    if let Some(next_cursor) = update.cursor.as_ref() {
                        cursor = Some(next_cursor.cursor.clone());
                    }
                    sender.try_send(update).map_err(|error| match error {
                        mpsc::error::TrySendError::Full(_) => AdapterError::QueueFull,
                        mpsc::error::TrySendError::Closed(_) => AdapterError::Cancelled,
                    })?;
                }
                tokio::select! {
                    _ = cancellation.cancelled() => return Ok(()),
                    _ = tokio::time::sleep(Duration::from_millis(10)) => {}
                }
            }
        });
    }

    pub async fn shutdown(mut self) -> Result<(), AdapterError> {
        self.cancellation.cancel();
        while let Some(result) = self.tasks.join_next().await {
            result.map_err(|_| AdapterError::Failure)??;
        }
        Ok(())
    }
}
