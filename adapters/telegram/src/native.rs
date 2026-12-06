//! Feature-gated direct bindings to the official TDLib JSON C interface.
//!
//! Safety boundary:
//! - the `Library` outlives every copied function pointer;
//! - each opaque client pointer is owned by exactly one `TdJsonClient`;
//! - all native calls are serialized per client;
//! - returned C strings are copied before the next receive/execute call; and
//! - the client is destroyed before its library is dropped.

use std::collections::{BTreeMap, VecDeque};
use std::ffi::{CStr, CString, c_char, c_double, c_void};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use libloading::Library;
use serde_json::{Value, json};
use thiserror::Error;
use tokio::sync::Mutex as AsyncMutex;
use wall_e_core::SecretValue;
use wall_e_core::ids::{AccountId, Cursor};
use wall_e_core::models::{ChatKind, RemoteTarget};
use wall_e_core::value_objects::{DisplayName, MessageBody};

use crate::{
    TelegramAccountSettings, TelegramAuthState, TelegramAuthorizationSnapshot, TelegramChat,
    TelegramMessage, TelegramMessageKind, TelegramTransport, TelegramTransportError,
    TelegramUpdatePage,
};

const NATIVE_POLL_INTERVAL: Duration = Duration::from_millis(10);
const MAX_DRAIN_PER_POLL: usize = 32;
const MAX_CHAT_LIST: i64 = 100;
const MAX_HISTORY: u32 = 100;
const TDLIB_LOG_VERBOSITY_LEVEL: i32 = 0;

type CreateFn = unsafe extern "C" fn() -> *mut c_void;
type ExecuteFn = unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_char;
type SendFn = unsafe extern "C" fn(*mut c_void, *const c_char);
type ReceiveFn = unsafe extern "C" fn(*mut c_void, c_double) -> *const c_char;
type DestroyFn = unsafe extern "C" fn(*mut c_void);

#[derive(Debug, Error)]
pub enum NativeTransportError {
    #[error("native TDLib configuration is invalid: {0}")]
    InvalidConfig(&'static str),
    #[error("native TDLib library could not be loaded")]
    LibraryLoad,
    #[error("native TDLib symbol is missing: {0}")]
    MissingSymbol(&'static str),
}

/// Evidence from a non-authenticating request against a real TDLib client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeClientVerification {
    pub tdlib_version: String,
}

#[derive(Debug, Clone)]
pub struct NativeTdJsonTransportConfig {
    pub library_path: PathBuf,
    pub session_root: PathBuf,
    pub request_timeout: Duration,
    pub queue_capacity: usize,
}

impl NativeTdJsonTransportConfig {
    fn validate(&self) -> Result<(), NativeTransportError> {
        if !self.library_path.is_absolute() {
            return Err(NativeTransportError::InvalidConfig("library path must be absolute"));
        }
        if !self.session_root.is_absolute() {
            return Err(NativeTransportError::InvalidConfig("session root must be absolute"));
        }
        if !(Duration::from_millis(1)..=Duration::from_secs(60)).contains(&self.request_timeout) {
            return Err(NativeTransportError::InvalidConfig("request timeout is outside 1ms..60s"));
        }
        if !(1..=4_096).contains(&self.queue_capacity) {
            return Err(NativeTransportError::InvalidConfig(
                "event queue capacity is outside 1..4096",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct NativeSymbols {
    create: CreateFn,
    execute: ExecuteFn,
    send: SendFn,
    receive: ReceiveFn,
    destroy: DestroyFn,
}

struct NativeLibrary {
    // This field deliberately remains owned by the symbol table. It must stay
    // alive until every TdJsonClient has been destroyed.
    _library: Option<Library>,
    symbols: NativeSymbols,
}

impl NativeLibrary {
    fn load(path: &Path) -> Result<Arc<Self>, NativeTransportError> {
        // SAFETY: The path is validated by the caller as an absolute,
        // application-controlled path. We copy symbol function pointers while
        // retaining the Library for the complete lifetime of the table.
        let library =
            unsafe { Library::new(path) }.map_err(|_| NativeTransportError::LibraryLoad)?;
        let symbols = unsafe {
            NativeSymbols {
                create: *library
                    .get(b"td_json_client_create\0")
                    .map_err(|_| NativeTransportError::MissingSymbol("td_json_client_create"))?,
                execute: *library
                    .get(b"td_json_client_execute\0")
                    .map_err(|_| NativeTransportError::MissingSymbol("td_json_client_execute"))?,
                send: *library
                    .get(b"td_json_client_send\0")
                    .map_err(|_| NativeTransportError::MissingSymbol("td_json_client_send"))?,
                receive: *library
                    .get(b"td_json_client_receive\0")
                    .map_err(|_| NativeTransportError::MissingSymbol("td_json_client_receive"))?,
                destroy: *library
                    .get(b"td_json_client_destroy\0")
                    .map_err(|_| NativeTransportError::MissingSymbol("td_json_client_destroy"))?,
            }
        };
        Ok(Arc::new(Self { _library: Some(library), symbols }))
    }

    #[cfg(test)]
    fn test(symbols: NativeSymbols) -> Arc<Self> {
        Arc::new(Self { _library: None, symbols })
    }
}

struct TdJsonClient {
    library: Arc<NativeLibrary>,
    pointer: NonNull<c_void>,
}

// The pointer is only accessed while the owning client's mutex is held. The
// TDLib C interface permits send from multiple threads, but this module uses a
// single serialized access path so receive cannot race with another call.
unsafe impl Send for TdJsonClient {}
unsafe impl Sync for TdJsonClient {}

impl TdJsonClient {
    fn new(library: Arc<NativeLibrary>) -> Result<Self, TelegramTransportError> {
        // SAFETY: `create` is an official TDLib function loaded from the
        // retained Library. A null pointer is rejected before construction.
        let pointer = unsafe { (library.symbols.create)() };
        let pointer = NonNull::new(pointer).ok_or(TelegramTransportError::NativeUnavailable)?;
        Ok(Self { library, pointer })
    }

    fn send(&self, request: &str) -> Result<(), TelegramTransportError> {
        let request = CString::new(request).map_err(|_| TelegramTransportError::NativeProtocol)?;
        // SAFETY: `pointer` is owned by self and `request` is NUL-terminated
        // for the duration of the call, as required by the C ABI.
        unsafe { (self.library.symbols.send)(self.pointer.as_ptr(), request.as_ptr()) };
        Ok(())
    }

    fn execute(&self, request: &str) -> Result<(), TelegramTransportError> {
        let request = CString::new(request).map_err(|_| TelegramTransportError::NativeProtocol)?;
        // SAFETY: `pointer` is owned by self and `request` is NUL-terminated
        // for the duration of the synchronous execute call.
        unsafe {
            (self.library.symbols.execute)(self.pointer.as_ptr(), request.as_ptr());
        }
        Ok(())
    }

    fn receive_now(&self) -> Result<Option<String>, TelegramTransportError> {
        // SAFETY: A zero timeout is non-blocking. The returned pointer is
        // copied immediately while TDLib guarantees it remains valid until
        // the next receive/execute call on this client.
        let response = unsafe { (self.library.symbols.receive)(self.pointer.as_ptr(), 0.0) };
        let Some(response) = NonNull::new(response.cast_mut()) else {
            return Ok(None);
        };
        let response = unsafe { CStr::from_ptr(response.as_ptr()) }
            .to_str()
            .map_err(|_| TelegramTransportError::NativeProtocol)?
            .to_owned();
        Ok(Some(response))
    }
}

impl Drop for TdJsonClient {
    fn drop(&mut self) {
        // SAFETY: self is the unique owner of the client pointer and the
        // library is retained in self.library until this destructor returns.
        unsafe { (self.library.symbols.destroy)(self.pointer.as_ptr()) };
    }
}

struct TdSession {
    client: Mutex<TdJsonClient>,
    request_lock: AsyncMutex<()>,
    updates: Mutex<VecDeque<Value>>,
    next_extra: AtomicU64,
    closed: AtomicBool,
    queue_capacity: usize,
    storage_path: PathBuf,
}

impl TdSession {
    fn new(
        library: Arc<NativeLibrary>,
        storage_path: PathBuf,
        queue_capacity: usize,
    ) -> Result<Arc<Self>, TelegramTransportError> {
        let client = TdJsonClient::new(library)?;
        client.execute(&format!(
            "{{\"@type\":\"setLogVerbosityLevel\",\"new_verbosity_level\":{TDLIB_LOG_VERBOSITY_LEVEL}}}"
        ))?;
        Ok(Arc::new(Self {
            client: Mutex::new(client),
            request_lock: AsyncMutex::new(()),
            updates: Mutex::new(VecDeque::with_capacity(queue_capacity)),
            next_extra: AtomicU64::new(1),
            closed: AtomicBool::new(false),
            queue_capacity,
            storage_path,
        }))
    }

    fn send(&self, request: &Value) -> Result<(), TelegramTransportError> {
        let serialized =
            serde_json::to_string(request).map_err(|_| TelegramTransportError::NativeProtocol)?;
        self.client.lock().map_err(|_| TelegramTransportError::NativeClosed)?.send(&serialized)
    }

    fn receive_now(&self) -> Result<Option<Value>, TelegramTransportError> {
        let raw =
            self.client.lock().map_err(|_| TelegramTransportError::NativeClosed)?.receive_now()?;
        raw.map(|value| {
            serde_json::from_str(&value).map_err(|_| TelegramTransportError::NativeProtocol)
        })
        .transpose()
    }

    fn push_update(&self, update: Value) -> Result<(), TelegramTransportError> {
        let mut updates = self.updates.lock().map_err(|_| TelegramTransportError::NativeClosed)?;
        if updates.len() >= self.queue_capacity {
            return Err(TelegramTransportError::NativeProtocol);
        }
        updates.push_back(update);
        Ok(())
    }

    fn queued_auth_snapshot(
        &self,
    ) -> Result<Option<TelegramAuthorizationSnapshot>, TelegramTransportError> {
        let updates = self.updates.lock().map_err(|_| TelegramTransportError::NativeClosed)?;
        Ok(updates.iter().rev().find_map(auth_snapshot_from_update))
    }

    fn drain_updates(&self) -> Result<Vec<Value>, TelegramTransportError> {
        let mut updates = self.updates.lock().map_err(|_| TelegramTransportError::NativeClosed)?;
        Ok(updates.drain(..).collect())
    }

    fn clear_auth_states(&self) -> Result<(), TelegramTransportError> {
        let mut updates = self.updates.lock().map_err(|_| TelegramTransportError::NativeClosed)?;
        updates.retain(|update| auth_state_from_update(update).is_none());
        Ok(())
    }
}

pub struct NativeTdJsonTransport {
    library: Arc<NativeLibrary>,
    config: NativeTdJsonTransportConfig,
    sessions: Mutex<BTreeMap<AccountId, Arc<TdSession>>>,
}

impl NativeTdJsonTransport {
    pub fn new(config: NativeTdJsonTransportConfig) -> Result<Self, NativeTransportError> {
        config.validate()?;
        let library = NativeLibrary::load(&config.library_path)?;
        Ok(Self { library, config, sessions: Mutex::new(BTreeMap::new()) })
    }

    fn session_path(&self, account_id: &AccountId) -> PathBuf {
        self.config.session_root.join(hex_encode(account_id.as_str().as_bytes()))
    }

    fn session(
        &self,
        account_id: &AccountId,
    ) -> Result<Option<Arc<TdSession>>, TelegramTransportError> {
        Ok(self
            .sessions
            .lock()
            .map_err(|_| TelegramTransportError::NativeClosed)?
            .get(account_id)
            .cloned())
    }

    fn create_session(
        &self,
        account_id: &AccountId,
    ) -> Result<Arc<TdSession>, TelegramTransportError> {
        let path = self.session_path(account_id);
        std::fs::create_dir_all(path.join("files"))
            .map_err(|_| TelegramTransportError::NativeUnavailable)?;
        restrict_directory(&path).map_err(|_| TelegramTransportError::NativeUnavailable)?;
        restrict_directory(&path.join("files"))
            .map_err(|_| TelegramTransportError::NativeUnavailable)?;
        let session = TdSession::new(self.library.clone(), path, self.config.queue_capacity)?;
        self.sessions
            .lock()
            .map_err(|_| TelegramTransportError::NativeClosed)?
            .insert(account_id.clone(), session.clone());
        Ok(session)
    }

    async fn request(
        &self,
        session: &Arc<TdSession>,
        mut request: Value,
    ) -> Result<Value, TelegramTransportError> {
        let _request_guard = session.request_lock.lock().await;
        let extra = format!("walle-{}", session.next_extra.fetch_add(1, Ordering::Relaxed));
        request
            .as_object_mut()
            .ok_or(TelegramTransportError::NativeProtocol)?
            .insert("@extra".to_owned(), Value::String(extra.clone()));
        session.send(&request)?;
        let deadline = Instant::now() + self.config.request_timeout;
        loop {
            if let Some(value) = session.receive_now()? {
                if value
                    .get("@type")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| kind.starts_with("update"))
                {
                    session.push_update(value)?;
                    continue;
                }
                if value.get("@extra").and_then(Value::as_str) == Some(extra.as_str()) {
                    if value.get("@type") == Some(&Value::String("error".to_owned())) {
                        return Err(map_tdlib_error(&value));
                    }
                    return Ok(value);
                }
                if value.get("@extra").is_some() {
                    return Err(TelegramTransportError::NativeProtocol);
                }
            }
            if Instant::now() >= deadline {
                return Err(TelegramTransportError::Timeout);
            }
            tokio::time::sleep(NATIVE_POLL_INTERVAL).await;
        }
    }

    async fn wait_for_auth_snapshot(
        &self,
        session: &Arc<TdSession>,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let deadline = Instant::now() + self.config.request_timeout;
        loop {
            if let Some(snapshot) = session.queued_auth_snapshot()? {
                return Ok(snapshot);
            }
            if let Some(value) = session.receive_now()? {
                if let Some(snapshot) = auth_snapshot_from_update(&value) {
                    session.push_update(value)?;
                    return Ok(snapshot);
                }
                if value.get("@type") == Some(&Value::String("error".to_owned())) {
                    return Err(map_tdlib_error(&value));
                }
            }
            if Instant::now() >= deadline {
                return Err(TelegramTransportError::Timeout);
            }
            tokio::time::sleep(NATIVE_POLL_INTERVAL).await;
        }
    }

    async fn initialize_session(
        &self,
        session: &Arc<TdSession>,
        settings: TelegramAccountSettings,
        api_hash: &SecretValue,
        database_key: &SecretValue,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        session.clear_auth_states()?;
        let params = json!({
            "@type": "setTdlibParameters",
            "use_test_dc": false,
            "database_directory": session.storage_path.to_string_lossy(),
            "files_directory": session.storage_path.join("files").to_string_lossy(),
            "use_file_database": true,
            "use_chat_info_database": true,
            "use_message_database": true,
            "use_secret_chats": false,
            "api_id": settings.api_id,
            "api_hash": api_hash.expose(),
            "database_encryption_key": encode_database_key(database_key),
            "system_language_code": "en",
            "device_model": "WALL-E",
            "application_version": env!("CARGO_PKG_VERSION"),
            "system_version": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            "enable_storage_optimizer": true,
        });
        self.request(session, params).await?;
        let snapshot = self.wait_for_auth_snapshot(session).await?;
        if snapshot.state == TelegramAuthState::WaitEncryptionKey {
            // The current TDLib contract receives the database key as bytes
            // in setTdlibParameters. A second checkDatabaseEncryptionKey
            // request would follow an obsolete flow, so fail closed if TDLib
            // still asks for a separate key operation.
            return Err(TelegramTransportError::NativeProtocol);
        }
        Ok(snapshot)
    }

    async fn authentication_request(
        &self,
        account_id: &AccountId,
        request: Value,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let session = self.session(account_id)?.ok_or(TelegramTransportError::AuthRequired)?;
        session.clear_auth_states()?;
        self.request(&session, request).await?;
        self.wait_for_auth_snapshot(&session).await
    }

    pub async fn authorization_snapshot(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let session = self.session(account_id)?.ok_or(TelegramTransportError::AuthRequired)?;
        let _request_guard = session.request_lock.lock().await;
        for _ in 0..MAX_DRAIN_PER_POLL {
            let Some(value) = session.receive_now()? else {
                break;
            };
            if value
                .get("@type")
                .and_then(Value::as_str)
                .is_some_and(|kind| kind.starts_with("update"))
            {
                session.push_update(value)?;
            } else if value.get("@type") == Some(&Value::String("error".to_owned())) {
                return Err(map_tdlib_error(&value));
            }
        }
        session.queued_auth_snapshot()?.ok_or(TelegramTransportError::AuthRequired)
    }

    async fn close_session(&self, session: Arc<TdSession>) -> Result<(), TelegramTransportError> {
        if session.closed.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        self.request(&session, json!({ "@type": "close" })).await.map(|_| ())
    }

    /// Closes every account-scoped TDLib client before the transport is
    /// dropped. Callers must await this during application shutdown.
    pub async fn shutdown(&self) -> Result<(), TelegramTransportError> {
        let account_ids = self
            .sessions
            .lock()
            .map_err(|_| TelegramTransportError::NativeClosed)?
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        for account_id in account_ids {
            self.disconnect(&account_id).await?;
        }
        Ok(())
    }

    /// Verifies the loaded library and a newly-created TDLib client without
    /// setting account parameters or authenticating. The `getOption` request
    /// is local and only asks TDLib for its version.
    pub async fn verify_native_client(
        &self,
    ) -> Result<NativeClientVerification, TelegramTransportError> {
        let probe_path = self.config.session_root.join("readiness-probe");
        std::fs::create_dir_all(probe_path.join("files"))
            .map_err(|_| TelegramTransportError::NativeUnavailable)?;
        restrict_directory(&probe_path).map_err(|_| TelegramTransportError::NativeUnavailable)?;
        restrict_directory(&probe_path.join("files"))
            .map_err(|_| TelegramTransportError::NativeUnavailable)?;

        let session =
            TdSession::new(self.library.clone(), probe_path.clone(), self.config.queue_capacity)?;
        let response =
            self.request(&session, json!({ "@type": "getOption", "name": "version" })).await;
        let close = self.close_session(session).await;
        let cleanup = std::fs::remove_dir_all(&probe_path)
            .map_err(|_| TelegramTransportError::NativeUnavailable);

        let response = response?;
        close?;
        cleanup?;
        let version = response
            .get("value")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .ok_or(TelegramTransportError::NativeProtocol)?
            .to_owned();
        Ok(NativeClientVerification { tdlib_version: version })
    }
}

#[async_trait::async_trait]
impl TelegramTransport for NativeTdJsonTransport {
    async fn initialize(
        &self,
        account_id: &AccountId,
        settings: TelegramAccountSettings,
        api_hash: &SecretValue,
        database_key: &SecretValue,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let settings = settings.validate()?;
        let session = self.session(account_id)?.unwrap_or(self.create_session(account_id)?);
        self.initialize_session(&session, settings, api_hash, database_key).await
    }

    async fn disconnect(&self, account_id: &AccountId) -> Result<(), TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Ok(());
        };
        self.close_session(session).await?;
        self.sessions.lock().map_err(|_| TelegramTransportError::NativeClosed)?.remove(account_id);
        Ok(())
    }

    async fn set_authentication_phone_number(
        &self,
        account_id: &AccountId,
        phone_number: &str,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        self.authentication_request(
            account_id,
            json!({
                "@type": "setAuthenticationPhoneNumber",
                "phone_number": phone_number,
                "settings": null,
            }),
        )
        .await
    }

    async fn check_authentication_code(
        &self,
        account_id: &AccountId,
        code: &str,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        self.authentication_request(
            account_id,
            json!({ "@type": "checkAuthenticationCode", "code": code }),
        )
        .await
    }

    async fn check_authentication_password(
        &self,
        account_id: &AccountId,
        password: &SecretValue,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        self.authentication_request(
            account_id,
            json!({ "@type": "checkAuthenticationPassword", "password": password.expose() }),
        )
        .await
    }

    async fn request_qr_code_authentication(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        self.authentication_request(
            account_id,
            json!({
                "@type": "requestQrCodeAuthentication",
                "other_user_ids": [],
            }),
        )
        .await
    }

    async fn cancel_authorization(
        &self,
        account_id: &AccountId,
    ) -> Result<(), TelegramTransportError> {
        self.disconnect(account_id).await
    }

    async fn log_out(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let session = self.session(account_id)?.ok_or(TelegramTransportError::AuthRequired)?;
        session.clear_auth_states()?;
        self.request(&session, json!({ "@type": "logOut" })).await?;
        let snapshot = self.wait_for_auth_snapshot(&session).await?;
        let snapshot = if snapshot.state == TelegramAuthState::LoggingOut {
            self.wait_for_auth_snapshot(&session).await?
        } else {
            snapshot
        };
        if snapshot.state == TelegramAuthState::Closed {
            self.sessions
                .lock()
                .map_err(|_| TelegramTransportError::NativeClosed)?
                .remove(account_id);
        }
        Ok(snapshot)
    }

    async fn poll_updates(
        &self,
        account_id: &AccountId,
        _cursor: Option<&Cursor>,
    ) -> Result<TelegramUpdatePage, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        for _ in 0..MAX_DRAIN_PER_POLL {
            let Some(value) = session.receive_now()? else {
                break;
            };
            if value
                .get("@type")
                .and_then(Value::as_str)
                .is_some_and(|kind| kind.starts_with("update"))
            {
                session.push_update(value)?;
            }
        }
        let messages = session
            .drain_updates()?
            .into_iter()
            .filter_map(|value| match telegram_message_from_update(&value) {
                Ok(message) => message.map(Ok),
                Err(error) => Some(Err(error)),
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(TelegramUpdatePage { messages, cursor: None })
    }

    async fn list_chats(
        &self,
        account_id: &AccountId,
    ) -> Result<Vec<TelegramChat>, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let result = self
            .request(
                &session,
                json!({
                    "@type": "getChats",
                    "chat_list": { "@type": "chatListMain" },
                    "limit": MAX_CHAT_LIST,
                }),
            )
            .await?;
        let ids = result
            .get("chat_ids")
            .and_then(Value::as_array)
            .ok_or(TelegramTransportError::NativeProtocol)?;
        let mut chats = Vec::with_capacity(ids.len());
        for chat_id in ids.iter().take(MAX_CHAT_LIST as usize) {
            let chat_id = value_as_string(chat_id).ok_or(TelegramTransportError::NativeProtocol)?;
            let response =
                self.request(&session, json!({ "@type": "getChat", "chat_id": chat_id })).await?;
            chats.push(parse_chat(&response)?);
        }
        Ok(chats)
    }

    async fn list_chat_history(
        &self,
        account_id: &AccountId,
        chat_id: &wall_e_core::RemoteId,
        from_message_id: Option<&wall_e_core::RemoteId>,
        limit: u32,
    ) -> Result<Vec<TelegramMessage>, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let limit = limit.clamp(1, MAX_HISTORY);
        let from_message_id = from_message_id
            .map(|value| value.as_str().parse::<i64>())
            .transpose()
            .map_err(|_| TelegramTransportError::InvalidResponse)?
            .unwrap_or_default();
        let result = self
            .request(
                &session,
                json!({
                    "@type": "getChatHistory",
                    "chat_id": chat_id.as_str(),
                    "from_message_id": from_message_id,
                    "offset": 0,
                    "limit": limit,
                    "only_local": false,
                }),
            )
            .await?;
        let messages = result
            .get("messages")
            .and_then(Value::as_array)
            .ok_or(TelegramTransportError::NativeProtocol)?
            .iter()
            .map(parse_telegram_message)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(messages)
    }

    async fn search_chats(
        &self,
        account_id: &AccountId,
        query: &str,
        limit: u32,
    ) -> Result<Vec<TelegramChat>, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let query = query.trim();
        if query.is_empty() || query.chars().count() > 256 || query.chars().any(char::is_control) {
            return Ok(Vec::new());
        }
        let result = self
            .request(
                &session,
                json!({
                    "@type": "searchChats",
                    "query": query,
                    "limit": limit.clamp(1, MAX_CHAT_LIST as u32),
                }),
            )
            .await?;
        let ids = result
            .get("chat_ids")
            .and_then(Value::as_array)
            .ok_or(TelegramTransportError::NativeProtocol)?;
        let mut chats = Vec::with_capacity(ids.len());
        for chat_id in ids.iter().take(MAX_CHAT_LIST as usize) {
            let chat_id = value_as_string(chat_id).ok_or(TelegramTransportError::NativeProtocol)?;
            let response =
                self.request(&session, json!({ "@type": "getChat", "chat_id": chat_id })).await?;
            chats.push(parse_chat(&response)?);
        }
        Ok(chats)
    }

    async fn send_text(
        &self,
        account_id: &AccountId,
        target: &RemoteTarget,
        text: &str,
    ) -> Result<(), TelegramTransportError> {
        self.send_text_with_reply(account_id, target, text, None).await
    }

    async fn send_text_reply(
        &self,
        account_id: &AccountId,
        target: &RemoteTarget,
        text: &str,
        reply_to_message_id: Option<&wall_e_core::RemoteId>,
    ) -> Result<(), TelegramTransportError> {
        self.send_text_with_reply(account_id, target, text, reply_to_message_id).await
    }
}

impl NativeTdJsonTransport {
    async fn send_text_with_reply(
        &self,
        account_id: &AccountId,
        target: &RemoteTarget,
        text: &str,
        reply_to_message_id: Option<&wall_e_core::RemoteId>,
    ) -> Result<(), TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let chat_id = match target {
            RemoteTarget::User(id) | RemoteTarget::Chat(id) => id.as_str(),
        };
        if chat_id.parse::<i64>().is_err() {
            return Err(TelegramTransportError::InvalidResponse);
        }
        let mut request = json!({
            "@type": "sendMessage",
            "chat_id": chat_id,
            "input_message_content": {
                "@type": "inputMessageText",
                "text": { "@type": "formattedText", "text": text },
            },
        });
        if let Some(message_id) = reply_to_message_id {
            request["reply_to"] = json!({
                "@type": "inputMessageReplyToMessage",
                "message_id": message_id.as_str(),
            });
        }
        self.request(&session, request).await.map(|_| ())
    }
}

fn auth_state_from_update(value: &Value) -> Option<TelegramAuthState> {
    auth_snapshot_from_update(value).map(|snapshot| snapshot.state)
}

fn auth_snapshot_from_update(value: &Value) -> Option<TelegramAuthorizationSnapshot> {
    if value.get("@type").and_then(Value::as_str) != Some("updateAuthorizationState") {
        return None;
    }
    let authorization_state = value.get("authorization_state")?;
    let state = match authorization_state.get("@type").and_then(Value::as_str)? {
        "authorizationStateWaitTdlibParameters" => TelegramAuthState::WaitTdlibParameters,
        "authorizationStateWaitEncryptionKey" => TelegramAuthState::WaitEncryptionKey,
        "authorizationStateWaitPhoneNumber" => TelegramAuthState::WaitPhoneNumber,
        "authorizationStateWaitCode" => TelegramAuthState::WaitCode,
        "authorizationStateWaitPassword" => TelegramAuthState::WaitPassword,
        "authorizationStateWaitEmailAddress" => TelegramAuthState::WaitEmailAddress,
        "authorizationStateWaitEmailCode" => TelegramAuthState::WaitEmailCode,
        "authorizationStateWaitOtherDeviceConfirmation" => {
            TelegramAuthState::WaitOtherDeviceConfirmation
        }
        "authorizationStateWaitRegistration" => TelegramAuthState::WaitRegistration,
        "authorizationStateWaitPremiumPurchase" => TelegramAuthState::WaitPremiumPurchase,
        "authorizationStateReady" => TelegramAuthState::Ready,
        "authorizationStateLoggingOut" => TelegramAuthState::LoggingOut,
        "authorizationStateClosing" => TelegramAuthState::Closing,
        "authorizationStateClosed" => TelegramAuthState::Closed,
        _ => TelegramAuthState::Failed,
    };
    let qr_link = (state == TelegramAuthState::WaitOtherDeviceConfirmation)
        .then(|| authorization_state.get("link").and_then(Value::as_str))
        .flatten()
        .filter(|link| {
            link.len() <= 4096
                && link.starts_with("tg://login?token=")
                && !link.chars().any(char::is_control)
        })
        .map(ToOwned::to_owned);
    Some(TelegramAuthorizationSnapshot { state, qr_link })
}

fn telegram_message_from_update(
    value: &Value,
) -> Result<Option<TelegramMessage>, TelegramTransportError> {
    if value.get("@type").and_then(Value::as_str) != Some("updateNewMessage") {
        return Ok(None);
    }
    let message = value.get("message").ok_or(TelegramTransportError::NativeProtocol)?;
    parse_telegram_message(message).map(Some)
}

fn parse_telegram_message(message: &Value) -> Result<TelegramMessage, TelegramTransportError> {
    let (kind, text, media_name) = parse_message_content(message.get("content"))?;
    let sender = message
        .pointer("/sender_id/user_id")
        .or_else(|| message.pointer("/sender_id/chat_id"))
        .and_then(value_as_string)
        .ok_or(TelegramTransportError::NativeProtocol)?;
    let message_id = message
        .get("id")
        .and_then(value_as_string)
        .ok_or(TelegramTransportError::NativeProtocol)?;
    let chat_id = message
        .get("chat_id")
        .and_then(value_as_string)
        .ok_or(TelegramTransportError::NativeProtocol)?;
    let timestamp_ms = message
        .get("date")
        .and_then(Value::as_i64)
        .ok_or(TelegramTransportError::NativeProtocol)?
        .checked_mul(1_000)
        .ok_or(TelegramTransportError::NativeProtocol)?;
    let reply_to_message_id = message
        .get("reply_to")
        .and_then(|value| value.get("message_id"))
        .and_then(value_as_string)
        .map(wall_e_core::RemoteId::new)
        .transpose()
        .map_err(|_| TelegramTransportError::NativeProtocol)?;
    Ok(TelegramMessage {
        message_id: wall_e_core::RemoteId::new(message_id)
            .map_err(|_| TelegramTransportError::NativeProtocol)?,
        chat_id: wall_e_core::RemoteId::new(chat_id)
            .map_err(|_| TelegramTransportError::NativeProtocol)?,
        sender_id: wall_e_core::RemoteId::new(sender)
            .map_err(|_| TelegramTransportError::NativeProtocol)?,
        text: MessageBody::new(text).map_err(|_| TelegramTransportError::NativeProtocol)?,
        timestamp_ms,
        outgoing: message.get("is_outgoing").and_then(Value::as_bool).unwrap_or(false),
        kind,
        media_name,
        reply_to_message_id,
    })
}

fn parse_message_content(
    content: Option<&Value>,
) -> Result<(TelegramMessageKind, String, Option<String>), TelegramTransportError> {
    let content = content.ok_or(TelegramTransportError::NativeProtocol)?;
    let content_type = content
        .get("@type")
        .and_then(Value::as_str)
        .ok_or(TelegramTransportError::NativeProtocol)?;
    let caption = || {
        content
            .pointer("/caption/text")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
    };
    let result = match content_type {
        "messageText" => (
            TelegramMessageKind::Text,
            content
                .pointer("/text/text")
                .and_then(Value::as_str)
                .ok_or(TelegramTransportError::NativeProtocol)?
                .to_owned(),
            None,
        ),
        "messagePhoto" => (
            TelegramMessageKind::Photo,
            caption().unwrap_or_else(|| "[Photo]".to_owned()),
            Some("Photo".to_owned()),
        ),
        "messageDocument" => (
            TelegramMessageKind::Document,
            caption().unwrap_or_else(|| "[Document]".to_owned()),
            content.pointer("/document/file_name").and_then(Value::as_str).map(ToOwned::to_owned),
        ),
        _ => (
            TelegramMessageKind::Unsupported,
            format!("[Unsupported Telegram message: {content_type}]"),
            None,
        ),
    };
    Ok(result)
}

fn parse_chat(value: &Value) -> Result<TelegramChat, TelegramTransportError> {
    let chat_id =
        value.get("id").and_then(value_as_string).ok_or(TelegramTransportError::NativeProtocol)?;
    let title =
        value.get("title").and_then(Value::as_str).ok_or(TelegramTransportError::NativeProtocol)?;
    let kind = match value.pointer("/type/@type").and_then(Value::as_str) {
        Some("chatTypePrivate") | Some("chatTypeSecret") => ChatKind::Direct,
        Some("chatTypeSupergroup")
            if value.pointer("/type/is_channel").and_then(Value::as_bool) == Some(true) =>
        {
            ChatKind::Channel
        }
        Some("chatTypeBasicGroup") | Some("chatTypeSupergroup") => ChatKind::Group,
        _ => ChatKind::Unknown,
    };
    Ok(TelegramChat {
        remote_chat_id: wall_e_core::RemoteId::new(chat_id)
            .map_err(|_| TelegramTransportError::NativeProtocol)?,
        title: DisplayName::new(title).map_err(|_| TelegramTransportError::NativeProtocol)?,
        kind,
        unread_count: value
            .get("unread_count")
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or_default(),
    })
}

fn value_as_string(value: &Value) -> Option<String> {
    value.as_str().map(ToOwned::to_owned).or_else(|| value.as_i64().map(|value| value.to_string()))
}

fn encode_database_key(key: &SecretValue) -> String {
    STANDARD.encode(key.expose().as_bytes())
}

fn map_tdlib_error(value: &Value) -> TelegramTransportError {
    let message = value.get("message").and_then(Value::as_str).unwrap_or_default();
    if let Some(seconds) = message.strip_prefix("FLOOD_WAIT_").and_then(|value| value.parse().ok())
    {
        return TelegramTransportError::FloodWait { retry_after_seconds: seconds };
    }
    let code = value.get("code").and_then(Value::as_i64).unwrap_or_default();
    match code {
        401 => TelegramTransportError::AuthRequired,
        403 => TelegramTransportError::PermissionDenied,
        _ => TelegramTransportError::InvalidResponse,
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(HEX[(byte >> 4) as usize] as char);
        encoded.push(HEX[(byte & 0x0f) as usize] as char);
    }
    encoded
}

fn restrict_directory(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    static OK_RESPONSE: &[u8] = b"{\"@type\":\"ok\"}\0";

    unsafe extern "C" fn fake_create() -> *mut c_void {
        Box::into_raw(Box::new(0_u8)).cast()
    }

    unsafe extern "C" fn fake_send(_client: *mut c_void, _request: *const c_char) {}

    unsafe extern "C" fn fake_execute(
        _client: *mut c_void,
        _request: *const c_char,
    ) -> *const c_char {
        std::ptr::null()
    }

    unsafe extern "C" fn fake_receive(_client: *mut c_void, _timeout: c_double) -> *const c_char {
        OK_RESPONSE.as_ptr().cast()
    }

    unsafe extern "C" fn fake_destroy(client: *mut c_void) {
        // SAFETY: fake_create allocated this exact pointer as a Box<u8>.
        unsafe { drop(Box::from_raw(client.cast::<u8>())) };
    }

    unsafe extern "C" fn null_create() -> *mut c_void {
        std::ptr::null_mut()
    }

    fn fake_library(create: CreateFn) -> Arc<NativeLibrary> {
        NativeLibrary::test(NativeSymbols {
            create,
            execute: fake_execute,
            send: fake_send,
            receive: fake_receive,
            destroy: fake_destroy,
        })
    }

    #[test]
    fn ffi_client_copies_response_and_destroys_owned_handle() {
        let client = TdJsonClient::new(fake_library(fake_create)).unwrap();
        client.send(r#"{"@type":"getOption"}"#).unwrap();
        assert_eq!(client.receive_now().unwrap().as_deref(), Some(r#"{"@type":"ok"}"#));
    }

    #[test]
    fn ffi_client_rejects_null_native_handle() {
        assert!(matches!(
            TdJsonClient::new(fake_library(null_create)),
            Err(TelegramTransportError::NativeUnavailable)
        ));
    }

    #[test]
    fn config_requires_absolute_paths_and_bounded_values() {
        let config = NativeTdJsonTransportConfig {
            library_path: PathBuf::from("tdjson.so"),
            session_root: PathBuf::from("/tmp/walle"),
            request_timeout: Duration::from_secs(1),
            queue_capacity: 32,
        };
        assert!(matches!(config.validate(), Err(NativeTransportError::InvalidConfig(_))));
    }

    #[test]
    fn missing_native_library_fails_closed_before_session_creation() {
        let config = NativeTdJsonTransportConfig {
            library_path: PathBuf::from("/definitely-not-a-tdlib-library"),
            session_root: PathBuf::from("/tmp/walle-native-test"),
            request_timeout: Duration::from_secs(1),
            queue_capacity: 32,
        };
        assert!(matches!(
            NativeTdJsonTransport::new(config),
            Err(NativeTransportError::LibraryLoad)
        ));
    }

    #[test]
    fn account_storage_path_is_not_path_traversal() {
        let account = AccountId::new("telegram/../account").unwrap();
        let encoded = hex_encode(account.as_str().as_bytes());
        assert!(!encoded.contains('/'));
        assert!(!encoded.contains(".."));
    }

    #[test]
    fn authorization_states_are_mapped_without_treating_wait_as_ready() {
        let value = json!({
            "@type": "updateAuthorizationState",
            "authorization_state": { "@type": "authorizationStateWaitEncryptionKey" }
        });
        assert_eq!(auth_state_from_update(&value), Some(TelegramAuthState::WaitEncryptionKey));
        let ready = json!({
            "@type": "updateAuthorizationState",
            "authorization_state": { "@type": "authorizationStateReady" }
        });
        assert_eq!(auth_state_from_update(&ready), Some(TelegramAuthState::Ready));
    }

    #[test]
    fn qr_links_are_extracted_only_from_verified_tdlib_states() {
        let first = json!({
            "@type": "updateAuthorizationState",
            "authorization_state": {
                "@type": "authorizationStateWaitOtherDeviceConfirmation",
                "link": "tg://login?token=synthetic-one"
            }
        });
        let snapshot = auth_snapshot_from_update(&first).unwrap();
        assert_eq!(snapshot.state, TelegramAuthState::WaitOtherDeviceConfirmation);
        assert_eq!(snapshot.qr_link.as_deref(), Some("tg://login?token=synthetic-one"));

        let malformed = json!({
            "@type": "updateAuthorizationState",
            "authorization_state": {
                "@type": "authorizationStateWaitOtherDeviceConfirmation",
                "link": "https://example.invalid/token"
            }
        });
        assert_eq!(auth_snapshot_from_update(&malformed).unwrap().qr_link, None);
    }

    #[test]
    fn database_key_uses_tdlib_json_bytes_encoding() {
        let key = SecretValue::new("synthetic-key").unwrap();
        assert_eq!(encode_database_key(&key), "c3ludGhldGljLWtleQ==");
    }

    #[test]
    fn malformed_updates_and_errors_fail_closed() {
        assert_eq!(
            telegram_message_from_update(&json!({ "@type": "updateNewMessage", "message": {} })),
            Err(TelegramTransportError::NativeProtocol)
        );
        assert_eq!(
            map_tdlib_error(&json!({ "@type": "error", "code": 429, "message": "FLOOD_WAIT_7" })),
            TelegramTransportError::FloodWait { retry_after_seconds: 7 }
        );
    }

    #[test]
    fn text_updates_are_normalized_from_tdlib_json() {
        let value = json!({
            "@type": "updateNewMessage",
            "message": {
                "id": 17,
                "chat_id": 42,
                "date": 1_700_000_000,
                "sender_id": { "@type": "messageSenderUser", "user_id": 9 },
                "content": {
                    "@type": "messageText",
                    "text": { "@type": "formattedText", "text": "synthetic" }
                }
            }
        });
        let message = telegram_message_from_update(&value).unwrap().unwrap();
        assert_eq!(message.message_id.as_str(), "17");
        assert_eq!(message.chat_id.as_str(), "42");
        assert_eq!(message.text.as_str(), "synthetic");
    }
}
