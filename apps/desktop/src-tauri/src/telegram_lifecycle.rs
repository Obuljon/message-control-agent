use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::async_runtime::TokioHandle;
use tokio::sync::Mutex as AsyncMutex;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use wall_e_adapter_telegram::{
    NativeInitializationDiagnostics, NativeTdJsonTransport, NativeTdJsonTransportConfig,
    TelegramAccountInfo, TelegramAccountSettings, TelegramAuthState, TelegramAuthorizationSnapshot,
    TelegramChat, TelegramChatRole, TelegramMediaContent, TelegramMediaPlan, TelegramMediaUse,
    TelegramMessage, TelegramNotifyTarget, TelegramTransport, TelegramTransportError,
    download_chat_photo, download_planned_media, plan_media_download,
};
use wall_e_core::ports::AccountRepository;
use wall_e_core::{
    AccountId, AccountState, CredentialKey, CredentialStore, Platform, RemoteId, RemoteTarget,
    SecretValue,
};
use wall_e_platform::OsCredentialStore;
use wall_e_runtime::RepositorySlot;
use wall_e_storage::SqliteRepositories;

use crate::storage::{ProtectedStorageStatus, ProtectedStorageStatusHandle};
use crate::telegram::application_config::TelegramApplicationConfig;
use crate::{TelegramClientState, TelegramConnectionState, TelegramNativeState};

/// New messages read from TDLib for one signed-in account. Delivered only to
/// the desktop shell (storage + UI event); never to the runtime adapter
/// registry, supervisor, automation, AI or any outbound path.
pub(crate) struct TelegramIncomingMessages {
    pub(crate) account_id: AccountId,
    pub(crate) messages: Vec<TelegramMessage>,
}

/// Bounded hand-off from the lifecycle tick to the desktop consumer. When the
/// consumer falls behind, batches are dropped: history refresh recovers them.
pub(crate) const TELEGRAM_INCOMING_CHANNEL_CAPACITY: usize = 64;

pub(crate) struct TelegramRecoveryConfig {
    pub(crate) repositories: RepositorySlot<SqliteRepositories>,
    pub(crate) application: TelegramApplicationConfig,
}

#[derive(Debug, Clone)]
pub(crate) struct TelegramLifecycleSnapshot {
    pub(crate) native_transport: TelegramNativeState,
    pub(crate) native_client: TelegramClientState,
    pub(crate) tdlib_version: Option<String>,
    pub(crate) state: TelegramConnectionState,
    pub(crate) supervisor_state: TelegramSupervisorState,
    pub(crate) last_failure_category: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TelegramSupervisorState {
    Disabled,
    Starting,
    Running,
    Stopped,
    Failed,
}

impl TelegramSupervisorState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone)]
pub(crate) struct TelegramAuthorizationHandle {
    transport: Arc<Mutex<Option<Arc<NativeTdJsonTransport>>>>,
    states: Arc<Mutex<BTreeMap<AccountId, TelegramAuthorizationSnapshot>>>,
    messages: Arc<Mutex<BTreeMap<AccountId, String>>>,
    initialization_lock: Arc<AsyncMutex<()>>,
    recovery_started: Arc<AtomicBool>,
}

impl TelegramAuthorizationHandle {
    fn new() -> Self {
        Self {
            transport: Arc::new(Mutex::new(None)),
            states: Arc::new(Mutex::new(BTreeMap::new())),
            messages: Arc::new(Mutex::new(BTreeMap::new())),
            initialization_lock: Arc::new(AsyncMutex::new(())),
            recovery_started: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(crate) async fn snapshot(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let transport =
            self.transport.lock().map_err(|_| TelegramTransportError::NativeClosed)?.clone();
        if let Some(transport) = transport {
            let has_session = transport.has_session(account_id)?;
            match transport.authorization_snapshot(account_id).await {
                Ok(snapshot) => {
                    self.set_snapshot(account_id, snapshot.clone())?;
                    return Ok(snapshot);
                }
                Err(TelegramTransportError::AuthRequired) if has_session => {
                    return self
                        .states
                        .lock()
                        .map_err(|_| TelegramTransportError::NativeClosed)?
                        .get(account_id)
                        .cloned()
                        .ok_or(TelegramTransportError::AuthRequired);
                }
                Err(TelegramTransportError::AuthRequired) => {
                    return self.closed_snapshot(account_id);
                }
                Err(error) => return Err(error),
            }
        }
        self.closed_snapshot(account_id)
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

    pub(crate) fn client_registered(&self, account_id: &AccountId) -> bool {
        self.transport
            .lock()
            .ok()
            .and_then(|transport| {
                transport.as_ref().map(|transport| transport.has_session(account_id))
            })
            .and_then(Result::ok)
            .unwrap_or(false)
    }

    pub(crate) fn initialization_diagnostics(
        &self,
        account_id: &AccountId,
    ) -> Option<NativeInitializationDiagnostics> {
        self.transport
            .lock()
            .ok()
            .and_then(|transport| transport.as_ref().cloned())
            .and_then(|transport| transport.initialization_diagnostics(account_id).ok().flatten())
    }

    pub(crate) fn forget_account(&self, account_id: &AccountId) {
        if let Ok(mut states) = self.states.lock() {
            states.remove(account_id);
        }
        if let Ok(mut messages) = self.messages.lock() {
            messages.remove(account_id);
        }
    }

    pub(crate) fn message(&self, account_id: &AccountId) -> Option<String> {
        self.messages.lock().ok().and_then(|messages| messages.get(account_id).cloned())
    }

    pub(crate) fn ready_account(&self) -> Option<AccountId> {
        self.states.lock().ok().and_then(|states| {
            states.iter().find_map(|(id, snapshot)| {
                (snapshot.state == TelegramAuthState::Ready).then(|| id.clone())
            })
        })
    }

    async fn refresh_authorization_states(&self) {
        let accounts = self
            .states
            .lock()
            .map(|states| states.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        for account_id in accounts {
            let state = self
                .states
                .lock()
                .ok()
                .and_then(|states| states.get(&account_id).map(|snapshot| snapshot.state));
            if matches!(
                state,
                None | Some(TelegramAuthState::Closed) | Some(TelegramAuthState::Ready)
            ) {
                continue;
            }
            if let Ok(snapshot) = self.snapshot(&account_id).await {
                let _ = self.set_snapshot(&account_id, snapshot);
            }
        }
    }

    /// Drain queued new-message updates for every signed-in account. Accounts
    /// that are not Ready, or have no registered client, are skipped; a
    /// failed read is skipped and retried on the next tick.
    async fn drain_incoming_messages(&self) -> Vec<TelegramIncomingMessages> {
        let Ok(transport) = self.transport() else {
            return Vec::new();
        };
        let ready = self
            .states
            .lock()
            .map(|states| {
                states
                    .iter()
                    .filter(|(_, snapshot)| snapshot.state == TelegramAuthState::Ready)
                    .map(|(account_id, _)| account_id.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let mut batches = Vec::new();
        for account_id in ready {
            if !transport.has_session(&account_id).unwrap_or(false) {
                continue;
            }
            if let Ok(page) = transport.poll_updates(&account_id, None).await
                && !page.messages.is_empty()
            {
                batches.push(TelegramIncomingMessages { account_id, messages: page.messages });
            }
        }
        batches
    }

    pub(crate) async fn initialize(
        &self,
        account_id: &AccountId,
        settings: TelegramAccountSettings,
        api_hash: &SecretValue,
        database_key: &SecretValue,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let _initialization_guard = self.initialization_lock.lock().await;
        let transport = self.transport()?;
        if let Ok(snapshot) = transport.authorization_snapshot(account_id).await
            && can_reuse_initialized_state(snapshot.state)
        {
            self.set_snapshot(account_id, snapshot.clone())?;
            return Ok(snapshot);
        }
        let snapshot = transport.initialize(account_id, settings, api_hash, database_key).await?;
        self.set_snapshot(account_id, snapshot.clone())?;
        Ok(snapshot)
    }

    async fn recover_persisted_accounts(
        &self,
        config: &TelegramRecoveryConfig,
    ) -> Result<(), TelegramTransportError> {
        if self.recovery_started.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let repositories = config
            .repositories
            .lock()
            .map_err(|_| TelegramTransportError::NativeClosed)?
            .clone()
            .ok_or(TelegramTransportError::AuthRequired)?;
        let accounts = repositories
            .list_accounts(Platform::Telegram)
            .await
            .map_err(|_| TelegramTransportError::InvalidResponse)?;
        let store = OsCredentialStore;
        for account in accounts {
            self.ensure_account(account.id.clone());
            if account.state != AccountState::Connected {
                self.clear_recovery_message(&account.id);
                let _ = self.set_snapshot(
                    &account.id,
                    TelegramAuthorizationSnapshot::new(TelegramAuthState::Closed),
                );
                continue;
            }
            let key = match CredentialKey::new(format!("telegram:account:{}:tdlib_key", account.id))
            {
                Ok(key) => key,
                Err(_) => {
                    self.record_recovery_message(
                        &account.id,
                        "Telegram session key reference is invalid.",
                    );
                    continue;
                }
            };
            let database_key = match store.retrieve(&key) {
                Ok(value) => value,
                Err(_) => {
                    self.record_recovery_message(
                        &account.id,
                        "Saved Telegram session key is unavailable; sign in again to recover this account.",
                    );
                    continue;
                }
            };
            match self
                .initialize(
                    &account.id,
                    TelegramAccountSettings { api_id: config.application.api_id },
                    &config.application.api_hash,
                    &database_key,
                )
                .await
            {
                Ok(_) => self.clear_recovery_message(&account.id),
                Err(error) => self.record_recovery_failure(&account.id, error).await,
            }
        }
        Ok(())
    }

    async fn record_recovery_failure(&self, account_id: &AccountId, error: TelegramTransportError) {
        if let Ok(transport) = self.transport() {
            let _ = transport.disconnect(account_id).await;
        }
        let _ = self.set_snapshot(
            account_id,
            TelegramAuthorizationSnapshot::new(TelegramAuthState::Closed),
        );
        self.record_recovery_message(account_id, recovery_failure_message(error));
    }

    fn record_recovery_message(&self, account_id: &AccountId, message: &str) {
        if let Ok(mut messages) = self.messages.lock() {
            messages.insert(account_id.clone(), message.to_owned());
        }
    }

    fn clear_recovery_message(&self, account_id: &AccountId) {
        if let Ok(mut messages) = self.messages.lock() {
            messages.remove(account_id);
        }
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

    pub(crate) async fn resolve_private_chat(
        &self,
        account_id: &AccountId,
        target: &TelegramNotifyTarget,
    ) -> Result<RemoteId, TelegramTransportError> {
        self.authorized_transport(account_id).await?.resolve_private_chat(account_id, target).await
    }

    pub(crate) async fn get_message(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
        message_id: &RemoteId,
    ) -> Result<TelegramMessage, TelegramTransportError> {
        self.authorized_transport(account_id)
            .await?
            .get_message(account_id, chat_id, message_id)
            .await
    }

    pub(crate) async fn get_chat(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
    ) -> Result<TelegramChat, TelegramTransportError> {
        self.authorized_transport(account_id).await?.get_chat(account_id, chat_id).await
    }

    pub(crate) async fn download_chat_photo(
        &self,
        account_id: &AccountId,
        chat: &TelegramChat,
    ) -> Result<TelegramMediaContent, TelegramTransportError> {
        let transport = self.authorized_transport(account_id).await?;
        download_chat_photo(transport.as_ref(), account_id, chat).await
    }

    /// Validates that a message's media may be downloaded for `usage`. The
    /// message is re-read from TDLib so the UI never supplies a file ID.
    pub(crate) async fn plan_message_media(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
        message_id: &RemoteId,
        usage: TelegramMediaUse,
    ) -> Result<TelegramMediaPlan, TelegramTransportError> {
        let message = self
            .authorized_transport(account_id)
            .await?
            .get_message(account_id, chat_id, message_id)
            .await?;
        plan_media_download(&message, usage)
    }

    pub(crate) async fn download_message_media(
        &self,
        account_id: &AccountId,
        plan: &TelegramMediaPlan,
    ) -> Result<TelegramMediaContent, TelegramTransportError> {
        let transport = self.authorized_transport(account_id).await?;
        download_planned_media(transport.as_ref(), account_id, plan).await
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

    pub(crate) async fn own_chat_role(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
    ) -> Result<TelegramChatRole, TelegramTransportError> {
        self.authorized_transport(account_id).await?.get_own_chat_role(account_id, chat_id).await
    }

    pub(crate) async fn is_private_chat_with_person(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
    ) -> Result<bool, TelegramTransportError> {
        self.authorized_transport(account_id)
            .await?
            .is_private_chat_with_person(account_id, chat_id)
            .await
    }

    pub(crate) async fn last_read_inbox_message_id(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
    ) -> Result<i64, TelegramTransportError> {
        self.authorized_transport(account_id)
            .await?
            .get_last_read_inbox_message_id(account_id, chat_id)
            .await
    }

    pub(crate) async fn last_read_outbox_message_id(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
    ) -> Result<i64, TelegramTransportError> {
        self.authorized_transport(account_id)
            .await?
            .get_last_read_outbox_message_id(account_id, chat_id)
            .await
    }

    pub(crate) async fn contact_card(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
    ) -> Result<wall_e_adapter_telegram::TelegramContactCard, TelegramTransportError> {
        self.authorized_transport(account_id).await?.get_contact_card(account_id, chat_id).await
    }

    pub(crate) async fn list_chat_members(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
    ) -> Result<Vec<wall_e_adapter_telegram::TelegramChatMember>, TelegramTransportError> {
        self.authorized_transport(account_id)
            .await?
            .list_chat_members(account_id, chat_id, 200)
            .await
    }

    pub(crate) async fn message_viewers(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
        message_id: &RemoteId,
    ) -> Result<Vec<i64>, TelegramTransportError> {
        self.authorized_transport(account_id)
            .await?
            .get_message_viewers(account_id, chat_id, message_id)
            .await
    }

    pub(crate) async fn send_text_with_mentions(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
        text: &str,
        mentions: &[wall_e_adapter_telegram::TelegramMentionSpan],
        reply_to_message_id: Option<&RemoteId>,
    ) -> Result<(), TelegramTransportError> {
        self.authorized_transport(account_id)
            .await?
            .send_text_with_mentions(account_id, chat_id, text, mentions, reply_to_message_id)
            .await
    }

    pub(crate) async fn account_info(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAccountInfo, TelegramTransportError> {
        self.authorized_transport(account_id).await?.get_account_info(account_id).await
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

    fn closed_snapshot(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let mut states = self.states.lock().map_err(|_| TelegramTransportError::NativeClosed)?;
        let snapshot = states
            .entry(account_id.clone())
            .or_insert_with(|| TelegramAuthorizationSnapshot::new(TelegramAuthState::Closed));
        if snapshot.state != TelegramAuthState::Closed {
            *snapshot = TelegramAuthorizationSnapshot::new(TelegramAuthState::Closed);
        }
        Ok(snapshot.clone())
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

fn can_reuse_initialized_state(state: TelegramAuthState) -> bool {
    !matches!(
        state,
        TelegramAuthState::Closed
            | TelegramAuthState::Failed
            | TelegramAuthState::WaitTdlibParameters
    )
}

fn recovery_failure_message(error: TelegramTransportError) -> &'static str {
    match error {
        TelegramTransportError::Timeout => {
            "Telegram session recovery timed out; start authorization again for this account."
        }
        TelegramTransportError::AuthRequired
        | TelegramTransportError::AuthorizationState(_)
        | TelegramTransportError::Cancelled => {
            "Saved Telegram session is not authorized; start authorization again for this account."
        }
        TelegramTransportError::NativeUnavailable | TelegramTransportError::NativeClosed => {
            "The managed Telegram client is unavailable; restart WALL-E and try authorization again."
        }
        _ => {
            "Telegram rejected the saved session initialization; start authorization again for this account."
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
        recovery: Option<TelegramRecoveryConfig>,
        incoming: Option<mpsc::Sender<TelegramIncomingMessages>>,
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
                            failed_snapshot(
                                TelegramNativeState::LibraryUnavailable,
                                TelegramClientState::NotChecked,
                                None,
                                TelegramConnectionState::Blocked,
                                "protected_storage_unavailable",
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
                        failed_snapshot(
                            TelegramNativeState::LibraryUnavailable,
                            TelegramClientState::VerificationFailed,
                            None,
                            TelegramConnectionState::Blocked,
                            "native_library_unavailable",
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
                        failed_snapshot(
                            TelegramNativeState::LibraryAvailable,
                            TelegramClientState::VerificationFailed,
                            None,
                            TelegramConnectionState::Blocked,
                            "native_client_verification_failed",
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

            if let Some(recovery) = recovery {
                let _ = task_authorization.recover_persisted_accounts(&recovery).await;
            }

            loop {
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
                        break;
                    }
                    _ = tokio::time::sleep(Duration::from_millis(250)) => {
                        task_authorization.refresh_authorization_states().await;
                        // Without this drain TDLib's bounded update queue
                        // fills (ADR-0024: consumers must keep draining).
                        // The batch is dropped when there is no consumer.
                        let batches = task_authorization.drain_incoming_messages().await;
                        if let Some(incoming) = incoming.as_ref() {
                            for batch in batches {
                                let _ = incoming.try_send(batch);
                            }
                        }
                    }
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
    let supervisor_state = match state {
        TelegramConnectionState::Disabled => TelegramSupervisorState::Disabled,
        TelegramConnectionState::WaitingForStorage => TelegramSupervisorState::Starting,
        TelegramConnectionState::ReadyForAuthorization => TelegramSupervisorState::Running,
        TelegramConnectionState::Blocked => TelegramSupervisorState::Failed,
        TelegramConnectionState::Stopped => TelegramSupervisorState::Stopped,
    };
    TelegramLifecycleSnapshot {
        native_transport,
        native_client,
        tdlib_version,
        state,
        supervisor_state,
        last_failure_category: None,
    }
}

fn failed_snapshot(
    native_transport: TelegramNativeState,
    native_client: TelegramClientState,
    tdlib_version: Option<String>,
    state: TelegramConnectionState,
    failure_category: &'static str,
) -> TelegramLifecycleSnapshot {
    TelegramLifecycleSnapshot {
        supervisor_state: TelegramSupervisorState::Failed,
        last_failure_category: Some(failure_category),
        ..snapshot(native_transport, native_client, tdlib_version, state)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn snapshot_does_not_report_cached_ready_without_a_registered_client() {
        let handle = TelegramAuthorizationHandle::new();
        let account_id = AccountId::new("telegram-synthetic").expect("synthetic account is valid");
        handle
            .set_snapshot(&account_id, TelegramAuthorizationSnapshot::new(TelegramAuthState::Ready))
            .expect("in-memory snapshot should be writable");

        let snapshot = handle.snapshot(&account_id).await.expect("closed fallback is safe");

        assert_eq!(snapshot.state, TelegramAuthState::Closed);
        assert!(!handle.client_registered(&account_id));
    }

    #[test]
    fn lifecycle_snapshot_exposes_safe_supervisor_categories() {
        let starting = snapshot(
            TelegramNativeState::LibraryUnavailable,
            TelegramClientState::NotChecked,
            None,
            TelegramConnectionState::WaitingForStorage,
        );
        assert_eq!(starting.supervisor_state, TelegramSupervisorState::Starting);
        assert_eq!(starting.last_failure_category, None);

        let failed = failed_snapshot(
            TelegramNativeState::LibraryAvailable,
            TelegramClientState::VerificationFailed,
            None,
            TelegramConnectionState::Blocked,
            "native_client_verification_failed",
        );
        assert_eq!(failed.supervisor_state, TelegramSupervisorState::Failed);
        assert_eq!(failed.last_failure_category, Some("native_client_verification_failed"));
    }

    #[test]
    fn tdlib_parameters_state_is_not_reused_as_initialized() {
        assert!(!can_reuse_initialized_state(TelegramAuthState::WaitTdlibParameters));
        assert!(!can_reuse_initialized_state(TelegramAuthState::Closed));
        assert!(!can_reuse_initialized_state(TelegramAuthState::Failed));
        assert!(can_reuse_initialized_state(TelegramAuthState::WaitPhoneNumber));
        assert!(can_reuse_initialized_state(TelegramAuthState::Ready));
    }
}
