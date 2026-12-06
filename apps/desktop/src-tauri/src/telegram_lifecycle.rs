use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::async_runtime::TokioHandle;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use wall_e_adapter_telegram::{
    NativeTdJsonTransport, NativeTdJsonTransportConfig, TelegramAccountSettings, TelegramAuthState,
    TelegramTransport, TelegramTransportError,
};
use wall_e_core::{AccountId, SecretValue};

use crate::storage::{ProtectedStorageStatus, ProtectedStorageStatusHandle};
use crate::{TelegramClientState, TelegramConnectionState, TelegramNativeState};

#[derive(Debug, Clone)]
pub(crate) struct TelegramLifecycleSnapshot {
    pub(crate) native_transport: TelegramNativeState,
    pub(crate) native_client: TelegramClientState,
    pub(crate) tdlib_version: Option<String>,
    pub(crate) state: TelegramConnectionState,
}

#[derive(Clone)]
pub(crate) struct TelegramAuthorizationHandle {
    transport: Arc<Mutex<Option<Arc<NativeTdJsonTransport>>>>,
    states: Arc<Mutex<BTreeMap<AccountId, TelegramAuthState>>>,
}

impl TelegramAuthorizationHandle {
    fn new() -> Self {
        Self {
            transport: Arc::new(Mutex::new(None)),
            states: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    pub(crate) fn state(&self, account_id: &AccountId) -> Option<TelegramAuthState> {
        self.states.lock().ok()?.get(account_id).copied()
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.transport.lock().map(|transport| transport.is_some()).unwrap_or(false)
    }

    pub(crate) async fn initialize(
        &self,
        account_id: &AccountId,
        settings: TelegramAccountSettings,
        api_hash: &SecretValue,
        database_key: &SecretValue,
    ) -> Result<TelegramAuthState, TelegramTransportError> {
        let transport = self.transport()?;
        let state = transport.initialize(account_id, settings, api_hash, database_key).await?;
        self.set_state(account_id, state)?;
        Ok(state)
    }

    pub(crate) async fn set_phone_number(
        &self,
        account_id: &AccountId,
        phone_number: &str,
    ) -> Result<TelegramAuthState, TelegramTransportError> {
        let state =
            self.transport()?.set_authentication_phone_number(account_id, phone_number).await?;
        self.set_state(account_id, state)?;
        Ok(state)
    }

    pub(crate) async fn check_code(
        &self,
        account_id: &AccountId,
        code: &str,
    ) -> Result<TelegramAuthState, TelegramTransportError> {
        let state = self.transport()?.check_authentication_code(account_id, code).await?;
        self.set_state(account_id, state)?;
        Ok(state)
    }

    pub(crate) async fn check_password(
        &self,
        account_id: &AccountId,
        password: &SecretValue,
    ) -> Result<TelegramAuthState, TelegramTransportError> {
        let state = self.transport()?.check_authentication_password(account_id, password).await?;
        self.set_state(account_id, state)?;
        Ok(state)
    }

    pub(crate) async fn cancel(
        &self,
        account_id: &AccountId,
    ) -> Result<(), TelegramTransportError> {
        self.transport()?.cancel_authorization(account_id).await?;
        self.set_state(account_id, TelegramAuthState::Closed)
    }

    pub(crate) async fn log_out(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAuthState, TelegramTransportError> {
        let state = self.transport()?.log_out(account_id).await?;
        self.set_state(account_id, state)?;
        Ok(state)
    }

    fn transport(&self) -> Result<Arc<NativeTdJsonTransport>, TelegramTransportError> {
        self.transport
            .lock()
            .map_err(|_| TelegramTransportError::NativeClosed)?
            .clone()
            .ok_or(TelegramTransportError::NativeUnavailable)
    }

    fn set_state(
        &self,
        account_id: &AccountId,
        state: TelegramAuthState,
    ) -> Result<(), TelegramTransportError> {
        self.states
            .lock()
            .map_err(|_| TelegramTransportError::NativeClosed)?
            .insert(account_id.clone(), state);
        Ok(())
    }

    fn set_transport(&self, transport: Arc<NativeTdJsonTransport>) {
        if let Ok(mut current) = self.transport.lock() {
            *current = Some(transport);
        }
    }

    fn clear_transport(&self) {
        if let Ok(mut current) = self.transport.lock() {
            *current = None;
        }
    }
}

pub(crate) struct TelegramLifecycle {
    status: Arc<Mutex<TelegramLifecycleSnapshot>>,
    authorization: TelegramAuthorizationHandle,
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
        let authorization = TelegramAuthorizationHandle::new();
        let Some((library_path, session_root)) = library_path.zip(session_root) else {
            return Self {
                status: Arc::new(Mutex::new(snapshot(
                    TelegramNativeState::LibraryUnavailable,
                    TelegramClientState::NotChecked,
                    None,
                    TelegramConnectionState::Disabled,
                ))),
                authorization,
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
        let task_authorization = authorization.clone();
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

            task_authorization.set_transport(transport.clone());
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
                    task_authorization.clear_transport();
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

        Self { status, authorization, cancellation, join: Some(join) }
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

    pub(crate) fn authorization(&self) -> TelegramAuthorizationHandle {
        self.authorization.clone()
    }

    pub(crate) async fn shutdown(&mut self) {
        self.cancellation.cancel();
        if let Some(join) = self.join.take() {
            let _ = join.await;
        }
        self.authorization.clear_transport();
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
