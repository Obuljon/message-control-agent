use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::async_runtime::TokioHandle;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use wall_e_adapter_telegram::{
    NativeTdJsonTransport, NativeTdJsonTransportConfig, TelegramAccountSettings, TelegramAuthState,
    TelegramAuthorizationSnapshot, TelegramChat, TelegramMessage, TelegramTransport,
    TelegramTransportError,
};
use wall_e_core::{AccountId, RemoteId, RemoteTarget, SecretValue};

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
    states: Arc<Mutex<BTreeMap<AccountId, TelegramAuthorizationSnapshot>>>,
}

impl TelegramAuthorizationHandle {
    fn new() -> Self {
        Self {
            transport: Arc::new(Mutex::new(None)),
            states: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    pub(crate) async fn snapshot(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let transport =
            self.transport.lock().map_err(|_| TelegramTransportError::NativeClosed)?.clone();
        if let Some(transport) = transport {
            match transport.authorization_snapshot(account_id).await {
                Ok(snapshot) => {
                    self.set_snapshot(account_id, snapshot.clone())?;
                    return Ok(snapshot);
                }
                Err(TelegramTransportError::AuthRequired) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(self
            .states
            .lock()
            .map_err(|_| TelegramTransportError::NativeClosed)?
            .get(account_id)
            .cloned()
            .unwrap_or_else(|| TelegramAuthorizationSnapshot::new(TelegramAuthState::Closed)))
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.transport.lock().map(|transport| transport.is_some()).unwrap_or(false)
    }

    pub(crate) fn known_accounts(&self) -> Vec<(AccountId, TelegramAuthState)> {
        let mut accounts: Vec<(AccountId, TelegramAuthState)> = self
            .states
            .lock()
            .map(|states| {
                states.iter().map(|(id, snapshot)| (id.clone(), snapshot.state)).collect()
            })
            .unwrap_or_default();
        accounts.sort_by(|left, right| left.0.cmp(&right.0));
        accounts
    }

    pub(crate) fn ensure_account(&self, account_id: AccountId) {
        if let Ok(mut states) = self.states.lock() {
            states
                .entry(account_id)
                .or_insert_with(|| TelegramAuthorizationSnapshot::new(TelegramAuthState::Closed));
        }
    }

    pub(crate) fn forget_account(&self, account_id: &AccountId) {
        if let Ok(mut states) = self.states.lock() {
            states.remove(account_id);
        }
    }

    pub(crate) fn ready_account(&self) -> Option<AccountId> {
        self.states.lock().ok().and_then(|states| {
            states.iter().find_map(|(id, snapshot)| {
                (snapshot.state == TelegramAuthState::Ready).then(|| id.clone())
            })
        })
    }

    pub(crate) async fn initialize(
        &self,
        account_id: &AccountId,
        settings: TelegramAccountSettings,
        api_hash: &SecretValue,
        database_key: &SecretValue,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let transport = self.transport()?;
        let snapshot = transport.initialize(account_id, settings, api_hash, database_key).await?;
        self.set_snapshot(account_id, snapshot.clone())?;
        Ok(snapshot)
    }

    pub(crate) async fn set_phone_number(
        &self,
        account_id: &AccountId,
        phone_number: &str,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let snapshot =
            self.transport()?.set_authentication_phone_number(account_id, phone_number).await?;
        self.set_snapshot(account_id, snapshot.clone())?;
        Ok(snapshot)
    }

    pub(crate) async fn check_code(
        &self,
        account_id: &AccountId,
        code: &str,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let snapshot = self.transport()?.check_authentication_code(account_id, code).await?;
        self.set_snapshot(account_id, snapshot.clone())?;
        Ok(snapshot)
    }

    pub(crate) async fn check_password(
        &self,
        account_id: &AccountId,
        password: &SecretValue,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let snapshot =
            self.transport()?.check_authentication_password(account_id, password).await?;
        self.set_snapshot(account_id, snapshot.clone())?;
        Ok(snapshot)
    }

    pub(crate) async fn request_qr(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let snapshot = self.transport()?.request_qr_code_authentication(account_id).await?;
        self.set_snapshot(account_id, snapshot.clone())?;
        Ok(snapshot)
    }

    pub(crate) async fn cancel(
        &self,
        account_id: &AccountId,
    ) -> Result<(), TelegramTransportError> {
        self.transport()?.cancel_authorization(account_id).await?;
        self.set_snapshot(account_id, TelegramAuthorizationSnapshot::new(TelegramAuthState::Closed))
    }

    pub(crate) async fn log_out(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let snapshot = self.transport()?.log_out(account_id).await?;
        self.set_snapshot(account_id, snapshot.clone())?;
        Ok(snapshot)
    }

    async fn authorized_transport(
        &self,
        account_id: &AccountId,
    ) -> Result<Arc<NativeTdJsonTransport>, TelegramTransportError> {
        let snapshot = self.snapshot(account_id).await?;
        if snapshot.state != TelegramAuthState::Ready {
            return Err(TelegramTransportError::AuthorizationState(snapshot.state));
        }
        self.transport()
    }

    pub(crate) async fn list_chats(
        &self,
        account_id: &AccountId,
    ) -> Result<Vec<TelegramChat>, TelegramTransportError> {
        self.authorized_transport(account_id).await?.list_chats(account_id).await
    }

    pub(crate) async fn search_chats(
        &self,
        account_id: &AccountId,
        query: &str,
    ) -> Result<Vec<TelegramChat>, TelegramTransportError> {
        self.authorized_transport(account_id).await?.search_chats(account_id, query, 100).await
    }

    pub(crate) async fn list_chat_history(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
        from_message_id: Option<&RemoteId>,
    ) -> Result<Vec<TelegramMessage>, TelegramTransportError> {
        self.authorized_transport(account_id)
            .await?
            .list_chat_history(account_id, chat_id, from_message_id, 100)
            .await
    }

    pub(crate) async fn send_text(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
        text: &str,
        reply_to_message_id: Option<&RemoteId>,
    ) -> Result<(), TelegramTransportError> {
        self.authorized_transport(account_id)
            .await?
            .send_text_reply(
                account_id,
                &RemoteTarget::Chat(chat_id.clone()),
                text,
                reply_to_message_id,
            )
            .await
    }

    fn transport(&self) -> Result<Arc<NativeTdJsonTransport>, TelegramTransportError> {
        self.transport
            .lock()
            .map_err(|_| TelegramTransportError::NativeClosed)?
            .clone()
            .ok_or(TelegramTransportError::NativeUnavailable)
    }

    fn set_snapshot(
        &self,
        account_id: &AccountId,
        snapshot: TelegramAuthorizationSnapshot,
    ) -> Result<(), TelegramTransportError> {
        self.states
            .lock()
            .map_err(|_| TelegramTransportError::NativeClosed)?
            .insert(account_id.clone(), snapshot);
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
