use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::async_runtime::TokioHandle;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use wall_e_platform::OsCredentialStore;
use wall_e_storage::{SqliteStore, StorageError};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case", tag = "state", content = "reason")]
pub(crate) enum ProtectedStorageStatus {
    Starting,
    Ready,
    Unavailable(String),
    Stopped,
}

pub(crate) type ProtectedStorageStatusHandle = Arc<Mutex<ProtectedStorageStatus>>;

pub(crate) struct ProtectedStorageRuntime {
    status: ProtectedStorageStatusHandle,
    cancellation: CancellationToken,
    join: Option<JoinHandle<()>>,
}

impl ProtectedStorageRuntime {
    pub(crate) fn start(handle: &TokioHandle, path: PathBuf, database_id: &'static str) -> Self {
        let status = Arc::new(Mutex::new(ProtectedStorageStatus::Starting));
        let cancellation = CancellationToken::new();
        let task_status = status.clone();
        let task_cancellation = cancellation.clone();
        let join = handle.spawn(async move {
            if OsCredentialStore::probe().is_err() {
                set_status(
                    &task_status,
                    ProtectedStorageStatus::Unavailable("credential_vault_unavailable".to_owned()),
                );
                return;
            }

            let credentials = Arc::new(OsCredentialStore);
            let result = tokio::select! {
                _ = task_cancellation.cancelled() => return,
                result = SqliteStore::connect_encrypted(&path, credentials, database_id) => result,
            };

            let store = match result {
                Ok(store) => store,
                Err(error) => {
                    set_status(
                        &task_status,
                        ProtectedStorageStatus::Unavailable(
                            storage_error_reason(&error).to_owned(),
                        ),
                    );
                    return;
                }
            };
            set_status(&task_status, ProtectedStorageStatus::Ready);

            tokio::select! {
                _ = task_cancellation.cancelled() => {
                    store.close().await;
                }
            }
            set_status(&task_status, ProtectedStorageStatus::Stopped);
        });

        Self { status, cancellation, join: Some(join) }
    }

    pub(crate) fn status(&self) -> ProtectedStorageStatus {
        self.status
            .lock()
            .map(|status| status.clone())
            .unwrap_or(ProtectedStorageStatus::Unavailable("storage_state_unavailable".to_owned()))
    }

    pub(crate) fn status_handle(&self) -> ProtectedStorageStatusHandle {
        self.status.clone()
    }

    pub(crate) async fn shutdown(&mut self) {
        self.cancellation.cancel();
        if let Some(join) = self.join.take() {
            let _ = join.await;
        }
        set_status(&self.status, ProtectedStorageStatus::Stopped);
    }
}

fn set_status(status: &ProtectedStorageStatusHandle, next: ProtectedStorageStatus) {
    if let Ok(mut current) = status.lock() {
        *current = next;
    }
}

fn storage_error_reason(error: &StorageError) -> &'static str {
    match error {
        StorageError::CredentialStoreUnavailable => "credential_vault_unavailable",
        StorageError::MissingDatabaseKey => "database_key_missing",
        StorageError::EncryptionRequired | StorageError::EncryptionUnavailable => {
            "encryption_unavailable"
        }
        StorageError::IntegrityCheckFailed(_) => "database_integrity_failed",
        _ => "encrypted_database_unavailable",
    }
}
