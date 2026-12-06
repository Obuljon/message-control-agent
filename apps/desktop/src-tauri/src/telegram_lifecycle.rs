use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::async_runtime::TokioHandle;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use wall_e_adapter_telegram::{NativeTdJsonTransport, NativeTdJsonTransportConfig};

use crate::storage::{ProtectedStorageStatus, ProtectedStorageStatusHandle};
use crate::{TelegramClientState, TelegramConnectionState, TelegramNativeState};

#[derive(Debug, Clone)]
pub(crate) struct TelegramLifecycleSnapshot {
    pub(crate) native_transport: TelegramNativeState,
    pub(crate) native_client: TelegramClientState,
    pub(crate) tdlib_version: Option<String>,
    pub(crate) state: TelegramConnectionState,
}

pub(crate) struct TelegramLifecycle {
    status: Arc<Mutex<TelegramLifecycleSnapshot>>,
    cancellation: CancellationToken,
    join: Option<JoinHandle<()>>,
}

impl TelegramLifecycle {
    pub(crate) fn start(
        handle: &TokioHandle,
        storage_status: ProtectedStorageStatusHandle,
        library_path: Option<PathBuf>,
        session_root: Option<PathBuf>,
    ) -> Self {
        let Some((library_path, session_root)) = library_path.zip(session_root) else {
            return Self {
                status: Arc::new(Mutex::new(snapshot(
                    TelegramNativeState::LibraryUnavailable,
                    TelegramClientState::NotChecked,
                    None,
                    TelegramConnectionState::Disabled,
                ))),
                cancellation: CancellationToken::new(),
                join: None,
            };
        };

        let status = Arc::new(Mutex::new(snapshot(
            TelegramNativeState::LibraryUnavailable,
            TelegramClientState::NotChecked,
            None,
            TelegramConnectionState::WaitingForStorage,
        )));
        let cancellation = CancellationToken::new();
        let task_status = status.clone();
        let task_cancellation = cancellation.clone();
        let join = handle.spawn(async move {
            loop {
                match read_storage_status(&storage_status) {
                    Ok(ProtectedStorageStatus::Ready) => break,
                    Ok(ProtectedStorageStatus::Unavailable(_))
                    | Ok(ProtectedStorageStatus::Stopped)
                    | Err(_) => {
                        set_status(
                            &task_status,
                            snapshot(
                                TelegramNativeState::LibraryUnavailable,
                                TelegramClientState::NotChecked,
                                None,
                                TelegramConnectionState::Blocked,
                            ),
                        );
                        return;
                    }
                    Ok(ProtectedStorageStatus::Starting) => {
                        tokio::select! {
                            _ = task_cancellation.cancelled() => return,
                            _ = tokio::time::sleep(Duration::from_millis(100)) => {}
                        }
                    }
                }
            }

            let config = NativeTdJsonTransportConfig {
                library_path,
                session_root,
                request_timeout: Duration::from_secs(10),
                queue_capacity: 32,
            };
            let transport = match NativeTdJsonTransport::new(config) {
                Ok(transport) => {
                    set_status(
                        &task_status,
                        snapshot(
                            TelegramNativeState::LibraryAvailable,
                            TelegramClientState::NotChecked,
                            None,
                            TelegramConnectionState::WaitingForStorage,
                        ),
                    );
                    Arc::new(transport)
                }
                Err(_) => {
                    set_status(
                        &task_status,
                        snapshot(
                            TelegramNativeState::LibraryUnavailable,
                            TelegramClientState::VerificationFailed,
                            None,
                            TelegramConnectionState::Blocked,
                        ),
                    );
                    return;
                }
            };

            let verification = tokio::select! {
                _ = task_cancellation.cancelled() => return,
                result = transport.verify_native_client() => result,
            };
            let version = match verification {
                Ok(verification) => verification.tdlib_version,
                Err(_) => {
                    set_status(
                        &task_status,
                        snapshot(
                            TelegramNativeState::LibraryAvailable,
                            TelegramClientState::VerificationFailed,
                            None,
                            TelegramConnectionState::Blocked,
                        ),
                    );
                    return;
                }
            };

            set_status(
                &task_status,
                snapshot(
                    TelegramNativeState::LibraryAvailable,
                    TelegramClientState::Verified,
                    Some(version),
                    TelegramConnectionState::ReadyForAuthorization,
                ),
            );

            tokio::select! {
                _ = task_cancellation.cancelled() => {
                    let _ = transport.shutdown().await;
                    set_status(
                        &task_status,
                        snapshot(
                            TelegramNativeState::LibraryAvailable,
                            TelegramClientState::Verified,
                            None,
                            TelegramConnectionState::Stopped,
                        ),
                    );
                }
            }
        });

        Self { status, cancellation, join: Some(join) }
    }

    pub(crate) fn snapshot(&self) -> TelegramLifecycleSnapshot {
        self.status.lock().map(|status| status.clone()).unwrap_or_else(|_| {
            snapshot(
                TelegramNativeState::LibraryUnavailable,
                TelegramClientState::VerificationFailed,
                None,
                TelegramConnectionState::Blocked,
            )
        })
    }

    pub(crate) async fn shutdown(&mut self) {
        self.cancellation.cancel();
        if let Some(join) = self.join.take() {
            let _ = join.await;
        }
    }
}

fn snapshot(
    native_transport: TelegramNativeState,
    native_client: TelegramClientState,
    tdlib_version: Option<String>,
    state: TelegramConnectionState,
) -> TelegramLifecycleSnapshot {
    TelegramLifecycleSnapshot { native_transport, native_client, tdlib_version, state }
}

fn set_status(status: &Arc<Mutex<TelegramLifecycleSnapshot>>, next: TelegramLifecycleSnapshot) {
    if let Ok(mut current) = status.lock() {
        *current = next;
    }
}

fn read_storage_status(
    status: &ProtectedStorageStatusHandle,
) -> Result<ProtectedStorageStatus, ()> {
    status.lock().map(|status| status.clone()).map_err(|_| ())
}
