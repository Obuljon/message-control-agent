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
    TelegramAccountInfo, TelegramAccountSettings, TelegramAuthState, TelegramAuthorizationSnapshot,
    TelegramChat, TelegramChatMember, TelegramChatPhoto, TelegramChatRole, TelegramConnectionState,
    TelegramContactCard, TelegramMedia, TelegramMediaFile, TelegramMentionSpan, TelegramMentions,
    TelegramMessage, TelegramMessageKind, TelegramMinithumbnail, TelegramNotifyTarget,
    TelegramTransport, TelegramTransportError, TelegramUpdatePage,
};

const NATIVE_POLL_INTERVAL: Duration = Duration::from_millis(10);
const MAX_DRAIN_PER_POLL: usize = 32;
const MAX_CHAT_LIST: i64 = 100;
const MAX_HISTORY: u32 = 100;
const TDLIB_LOG_VERBOSITY_LEVEL: i32 = 0;
/// Media downloads run in the background inside TDLib; WALL-E polls the file
/// state with short requests until it completes or this deadline passes.
const MEDIA_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
const MEDIA_DOWNLOAD_POLL_INTERVAL: Duration = Duration::from_millis(250);
/// Consecutive polls without an active or completed download before giving up.
const MEDIA_DOWNLOAD_MAX_IDLE_POLLS: u32 = 8;
/// TDLib download priority (1..=32); user-visible media is high priority.
const MEDIA_DOWNLOAD_PRIORITY: i64 = 16;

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

/// Secret-free, in-memory evidence for one account initialization attempt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NativeInitializationDiagnostics {
    pub stage: String,
    pub correlation_id: Option<String>,
    pub response_type: Option<String>,
    pub tdlib_error_code: Option<i64>,
    pub error_category: Option<String>,
    pub first_authorization_state: Option<TelegramAuthState>,
    pub next_authorization_state: Option<TelegramAuthState>,
    pub connection_state: Option<TelegramConnectionState>,
    pub elapsed_ms: u64,
    pub client_registered: bool,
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
    connection_state: Mutex<TelegramConnectionState>,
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
            connection_state: Mutex::new(TelegramConnectionState::Disconnected),
        }))
    }

    fn connection_state(&self) -> Result<TelegramConnectionState, TelegramTransportError> {
        self.connection_state
            .lock()
            .map(|state| *state)
            .map_err(|_| TelegramTransportError::NativeClosed)
    }

    fn record_connection_update(&self, value: &Value) -> Result<bool, TelegramTransportError> {
        let Some(connection_state) = connection_state_from_update(value)? else {
            return Ok(false);
        };
        *self.connection_state.lock().map_err(|_| TelegramTransportError::NativeClosed)? =
            connection_state;
        Ok(true)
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
            serde_json::from_str(&value).map_err(|_| TelegramTransportError::InvalidJsonResponse)
        })
        .transpose()
    }

    fn push_update(&self, update: Value) -> Result<(), TelegramTransportError> {
        // Only queue updates the transport consumes. TDLib emits dozens of
        // other updates (options, users, chats, reactions…) during
        // setTdlibParameters and after login; they are persisted in TDLib's
        // own database and queuing them filled the bounded queue, failing
        // initialization with `NativeProtocol` before WaitPhoneNumber.
        if !is_consumed_update(&update) {
            return Ok(());
        }
        let mut updates = self.updates.lock().map_err(|_| TelegramTransportError::NativeClosed)?;
        if updates.len() >= self.queue_capacity {
            // A full queue must never fail the request that happened to read
            // this update: doing so abandoned that request's response and
            // broke every later request. Evict the oldest new-message update
            // (history refresh recovers it); authorization states are kept.
            let evict = updates
                .iter()
                .position(|queued| {
                    queued.get("@type").and_then(Value::as_str) == Some("updateNewMessage")
                })
                .unwrap_or(0);
            updates.remove(evict);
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

    #[cfg(test)]
    fn drain_updates(&self) -> Result<Vec<Value>, TelegramTransportError> {
        let mut updates = self.updates.lock().map_err(|_| TelegramTransportError::NativeClosed)?;
        Ok(updates.drain(..).collect())
    }

    fn drain_message_updates(&self) -> Result<Vec<Value>, TelegramTransportError> {
        let mut updates = self.updates.lock().map_err(|_| TelegramTransportError::NativeClosed)?;
        let mut messages = Vec::new();
        updates.retain(|update| {
            if update.get("@type").and_then(Value::as_str) == Some("updateNewMessage") {
                messages.push(update.clone());
                false
            } else {
                true
            }
        });
        Ok(messages)
    }

    fn clear_auth_states(&self) -> Result<(), TelegramTransportError> {
        let mut updates = self.updates.lock().map_err(|_| TelegramTransportError::NativeClosed)?;
        updates.retain(|update| auth_state_from_update(update).is_none());
        Ok(())
    }

    fn discard_auth_state(&self, state: TelegramAuthState) -> Result<(), TelegramTransportError> {
        let mut updates = self.updates.lock().map_err(|_| TelegramTransportError::NativeClosed)?;
        updates.retain(|update| auth_state_from_update(update) != Some(state));
        Ok(())
    }
}

pub struct NativeTdJsonTransport {
    library: Arc<NativeLibrary>,
    config: NativeTdJsonTransportConfig,
    sessions: Mutex<BTreeMap<AccountId, Arc<TdSession>>>,
    initialization: Mutex<BTreeMap<AccountId, NativeInitializationDiagnostics>>,
}

impl NativeTdJsonTransport {
    pub fn new(config: NativeTdJsonTransportConfig) -> Result<Self, NativeTransportError> {
        config.validate()?;
        let library = NativeLibrary::load(&config.library_path)?;
        Ok(Self {
            library,
            config,
            sessions: Mutex::new(BTreeMap::new()),
            initialization: Mutex::new(BTreeMap::new()),
        })
    }

    pub fn initialization_diagnostics(
        &self,
        account_id: &AccountId,
    ) -> Result<Option<NativeInitializationDiagnostics>, TelegramTransportError> {
        self.initialization
            .lock()
            .map_err(|_| TelegramTransportError::NativeClosed)
            .map(|diagnostics| diagnostics.get(account_id).cloned())
    }

    fn update_initialization_diagnostics<F>(&self, account_id: &AccountId, update: F)
    where
        F: FnOnce(&mut NativeInitializationDiagnostics),
    {
        if let Ok(mut diagnostics) = self.initialization.lock() {
            update(diagnostics.entry(account_id.clone()).or_default());
        }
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

    /// Reports whether an account-scoped TDLib client is currently owned by
    /// this transport. This is a lifecycle diagnostic, not an authorization
    /// result; callers must still inspect the TDLib authorization state.
    pub fn has_session(&self, account_id: &AccountId) -> Result<bool, TelegramTransportError> {
        Ok(self.session(account_id)?.is_some())
    }

    fn session_or_create(
        &self,
        account_id: &AccountId,
    ) -> Result<Arc<TdSession>, TelegramTransportError> {
        match self.session(account_id)? {
            Some(session) => Ok(session),
            None => self.create_session(account_id),
        }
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
        self.update_initialization_diagnostics(account_id, |diagnostics| {
            diagnostics.stage = "client_created".to_owned();
            diagnostics.client_registered = false;
        });
        self.sessions
            .lock()
            .map_err(|_| TelegramTransportError::NativeClosed)?
            .insert(account_id.clone(), session.clone());
        self.update_initialization_diagnostics(account_id, |diagnostics| {
            diagnostics.stage = "managed_client_registered".to_owned();
            diagnostics.client_registered = true;
        });
        Ok(session)
    }

    async fn request(
        &self,
        session: &Arc<TdSession>,
        request: Value,
    ) -> Result<Value, TelegramTransportError> {
        self.request_internal(session, request, None).await
    }

    async fn request_for_account(
        &self,
        session: &Arc<TdSession>,
        request: Value,
        account_id: &AccountId,
    ) -> Result<Value, TelegramTransportError> {
        self.request_internal(session, request, Some(account_id)).await
    }

    async fn request_internal(
        &self,
        session: &Arc<TdSession>,
        mut request: Value,
        account_id: Option<&AccountId>,
    ) -> Result<Value, TelegramTransportError> {
        let _request_guard = session.request_lock.lock().await;
        let extra = format!("walle-{}", session.next_extra.fetch_add(1, Ordering::Relaxed));
        let started = Instant::now();
        request
            .as_object_mut()
            .ok_or(TelegramTransportError::NativeProtocol)?
            .insert("@extra".to_owned(), Value::String(extra.clone()));
        session.send(&request)?;
        if let Some(account_id) = account_id {
            self.update_initialization_diagnostics(account_id, |diagnostics| {
                diagnostics.stage = "request_sent".to_owned();
                diagnostics.correlation_id = Some(extra.clone());
                diagnostics.elapsed_ms = started.elapsed().as_millis() as u64;
            });
        }
        let deadline = Instant::now() + self.config.request_timeout;
        loop {
            if let Some(value) = session.receive_now()? {
                let kind = value
                    .get("@type")
                    .and_then(Value::as_str)
                    .ok_or(TelegramTransportError::MissingResponseType)?;
                if kind.starts_with("update") {
                    if kind == "updateAuthorizationState" {
                        let snapshot = parse_auth_snapshot(&value)?
                            .ok_or(TelegramTransportError::MissingAuthorizationField)?;
                        if let Some(account_id) = account_id {
                            self.update_initialization_diagnostics(account_id, |diagnostics| {
                                diagnostics.stage = "authorization_state_received".to_owned();
                                diagnostics.first_authorization_state.get_or_insert(snapshot.state);
                                diagnostics.next_authorization_state = Some(snapshot.state);
                                diagnostics.elapsed_ms = started.elapsed().as_millis() as u64;
                            });
                        }
                        session.push_update(value)?;
                    } else if !session.record_connection_update(&value)? {
                        session.push_update(value)?;
                    } else if let Some(account_id) = account_id {
                        let connection_state = session.connection_state()?;
                        self.update_initialization_diagnostics(account_id, |diagnostics| {
                            diagnostics.connection_state = Some(connection_state);
                            diagnostics.elapsed_ms = started.elapsed().as_millis() as u64;
                        });
                    }
                    continue;
                }
                if value.get("@extra").and_then(Value::as_str) == Some(extra.as_str()) {
                    if value.get("@type") == Some(&Value::String("error".to_owned())) {
                        if let Some(account_id) = account_id {
                            let code = value.get("code").and_then(Value::as_i64);
                            self.update_initialization_diagnostics(account_id, |diagnostics| {
                                diagnostics.stage = "tdlib_error_response".to_owned();
                                diagnostics.response_type = Some("error".to_owned());
                                diagnostics.tdlib_error_code = code;
                                diagnostics.error_category = Some(
                                    sanitized_tdlib_error_category(
                                        code,
                                        value.get("message").and_then(Value::as_str),
                                    )
                                    .to_owned(),
                                );
                                diagnostics.elapsed_ms = started.elapsed().as_millis() as u64;
                            });
                        }
                        return Err(map_tdlib_error(&value));
                    }
                    if let Some(account_id) = account_id {
                        self.update_initialization_diagnostics(account_id, |diagnostics| {
                            diagnostics.stage = "tdlib_response_received".to_owned();
                            diagnostics.response_type =
                                value.get("@type").and_then(Value::as_str).map(ToOwned::to_owned);
                            diagnostics.elapsed_ms = started.elapsed().as_millis() as u64;
                        });
                    }
                    return Ok(value);
                }
                if is_stale_response(&value, &extra) {
                    // The reply to an earlier request that already gave up
                    // (for example on timeout). Requests are serialized by
                    // `request_lock`, so it belongs to no one: skip it.
                    continue;
                }
                if value.get("@extra").is_some() {
                    if let Some(account_id) = account_id {
                        self.update_initialization_diagnostics(account_id, |diagnostics| {
                            diagnostics.stage = "request_correlation_mismatch".to_owned();
                            diagnostics.error_category = Some("correlation_mismatch".to_owned());
                            diagnostics.elapsed_ms = started.elapsed().as_millis() as u64;
                        });
                    }
                    return Err(TelegramTransportError::NativeProtocol);
                }
            }
            if Instant::now() >= deadline {
                if let Some(account_id) = account_id {
                    self.update_initialization_diagnostics(account_id, |diagnostics| {
                        diagnostics.stage = "request_timeout".to_owned();
                        diagnostics.error_category = Some("timeout".to_owned());
                        diagnostics.elapsed_ms = started.elapsed().as_millis() as u64;
                    });
                }
                return Err(TelegramTransportError::Timeout);
            }
            tokio::time::sleep(NATIVE_POLL_INTERVAL).await;
        }
    }

    async fn wait_for_auth_snapshot(
        &self,
        session: &Arc<TdSession>,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        self.wait_for_auth_snapshot_filtered(session, false, None).await
    }

    async fn wait_for_auth_snapshot_after_parameters(
        &self,
        session: &Arc<TdSession>,
        account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        self.wait_for_auth_snapshot_filtered(session, true, Some(account_id)).await
    }

    async fn wait_for_auth_snapshot_filtered(
        &self,
        session: &Arc<TdSession>,
        skip_tdlib_parameters: bool,
        account_id: Option<&AccountId>,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let deadline = Instant::now() + self.config.request_timeout;
        let started = Instant::now();
        loop {
            if let Some(mut snapshot) = session.queued_auth_snapshot()? {
                if skip_tdlib_parameters && snapshot.state == TelegramAuthState::WaitTdlibParameters
                {
                    session.discard_auth_state(TelegramAuthState::WaitTdlibParameters)?;
                    continue;
                }
                snapshot.connection_state = session.connection_state()?;
                if let Some(account_id) = account_id {
                    self.update_initialization_diagnostics(account_id, |diagnostics| {
                        diagnostics.stage = "next_authorization_state_received".to_owned();
                        diagnostics.next_authorization_state = Some(snapshot.state);
                        diagnostics.connection_state = Some(snapshot.connection_state);
                    });
                }
                return Ok(snapshot);
            }
            if let Some(value) = session.receive_now()? {
                if let Some(snapshot) = parse_auth_snapshot(&value)? {
                    if skip_tdlib_parameters
                        && snapshot.state == TelegramAuthState::WaitTdlibParameters
                    {
                        continue;
                    }
                    let mut snapshot = snapshot;
                    snapshot.connection_state = session.connection_state()?;
                    if let Some(account_id) = account_id {
                        self.update_initialization_diagnostics(account_id, |diagnostics| {
                            diagnostics.stage = "next_authorization_state_received".to_owned();
                            diagnostics.next_authorization_state = Some(snapshot.state);
                            diagnostics.connection_state = Some(snapshot.connection_state);
                        });
                    }
                    session.push_update(value)?;
                    return Ok(snapshot);
                }
                if session.record_connection_update(&value)? {
                    continue;
                }
                if value.get("@type") == Some(&Value::String("error".to_owned())) {
                    return Err(map_tdlib_error(&value));
                }
            }
            if Instant::now() >= deadline {
                if let Some(account_id) = account_id {
                    self.update_initialization_diagnostics(account_id, |diagnostics| {
                        diagnostics.stage = "authorization_state_timeout".to_owned();
                        diagnostics.error_category = Some("timeout".to_owned());
                        diagnostics.elapsed_ms = started.elapsed().as_millis() as u64;
                    });
                }
                return Err(TelegramTransportError::Timeout);
            }
            tokio::time::sleep(NATIVE_POLL_INTERVAL).await;
        }
    }

    async fn initialize_session(
        &self,
        account_id: &AccountId,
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
        self.update_initialization_diagnostics(account_id, |diagnostics| {
            diagnostics.stage = "set_tdlib_parameters_sent".to_owned();
            diagnostics.client_registered = true;
        });
        let response = self.request_for_account(session, params, account_id).await?;
        let response_type = response.get("@type").and_then(Value::as_str);
        if response_type != Some("ok") {
            self.update_initialization_diagnostics(account_id, |diagnostics| {
                diagnostics.stage = "set_tdlib_parameters_invalid_response".to_owned();
                diagnostics.error_category = Some("unexpected_response_type".to_owned());
            });
            return Err(TelegramTransportError::NativeProtocol);
        }
        self.update_initialization_diagnostics(account_id, |diagnostics| {
            diagnostics.stage = "set_tdlib_parameters_response_received".to_owned();
            diagnostics.response_type = Some("ok".to_owned());
        });
        // TDLib can emit the initial WaitTdlibParameters update before the
        // setTdlibParameters response is observed. It is a precondition, not
        // the post-parameter authorization state, so do not return it as if
        // initialization had stopped there.
        session.discard_auth_state(TelegramAuthState::WaitTdlibParameters)?;
        let snapshot = self.wait_for_auth_snapshot_after_parameters(session, account_id).await?;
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
            let kind = value
                .get("@type")
                .and_then(Value::as_str)
                .ok_or(TelegramTransportError::MissingResponseType)?;
            if kind.starts_with("update") {
                if kind == "updateAuthorizationState" {
                    parse_auth_snapshot(&value)?;
                    session.push_update(value)?;
                } else if !session.record_connection_update(&value)? {
                    session.push_update(value)?;
                }
            } else if value.get("@type") == Some(&Value::String("error".to_owned())) {
                return Err(map_tdlib_error(&value));
            }
        }
        let mut snapshot =
            session.queued_auth_snapshot()?.ok_or(TelegramTransportError::AuthRequired)?;
        snapshot.connection_state = session.connection_state()?;
        Ok(snapshot)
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
        let session = self.session_or_create(account_id)?;
        self.initialize_session(account_id, &session, settings, api_hash, database_key).await
    }

    async fn disconnect(&self, account_id: &AccountId) -> Result<(), TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Ok(());
        };
        let close_result = self.close_session(session).await;
        self.sessions.lock().map_err(|_| TelegramTransportError::NativeClosed)?.remove(account_id);
        self.update_initialization_diagnostics(account_id, |diagnostics| {
            diagnostics.client_registered = false;
        });
        close_result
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

    async fn get_account_info(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAccountInfo, TelegramTransportError> {
        let session = self.session(account_id)?.ok_or(TelegramTransportError::AuthRequired)?;
        let snapshot = self.authorization_snapshot(account_id).await?;
        if snapshot.state != TelegramAuthState::Ready {
            return Err(TelegramTransportError::AuthorizationState(snapshot.state));
        }
        let response = self.request(&session, json!({ "@type": "getMe" })).await?;
        parse_account_info(&response)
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
        // Hold the request lock while reading TDLib's single receive stream so
        // a concurrent request's response is never consumed and dropped here.
        let request_guard = session.request_lock.lock().await;
        for _ in 0..MAX_DRAIN_PER_POLL {
            let Some(value) = session.receive_now()? else {
                break;
            };
            let kind = value
                .get("@type")
                .and_then(Value::as_str)
                .ok_or(TelegramTransportError::MissingResponseType)?;
            if kind.starts_with("update") {
                if kind == "updateAuthorizationState" {
                    parse_auth_snapshot(&value)?;
                    session.push_update(value)?;
                } else if !session.record_connection_update(&value)? {
                    session.push_update(value)?;
                }
            }
        }
        drop(request_guard);
        // Only message updates are taken; authorization states stay queued for
        // the authorization flow. A message that cannot be parsed is skipped
        // rather than discarding the rest of the batch.
        let messages = session
            .drain_message_updates()?
            .iter()
            .filter_map(|value| telegram_message_from_update(value).ok().flatten())
            .collect();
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

    async fn resolve_private_chat(
        &self,
        account_id: &AccountId,
        target: &TelegramNotifyTarget,
    ) -> Result<wall_e_core::RemoteId, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let chat = match target {
            TelegramNotifyTarget::SavedMessages => {
                let me = self.request(&session, json!({ "@type": "getMe" })).await?;
                let user_id = me
                    .get("id")
                    .and_then(Value::as_i64)
                    .ok_or(TelegramTransportError::NativeProtocol)?;
                self.request(
                    &session,
                    json!({ "@type": "createPrivateChat", "user_id": user_id, "force": false }),
                )
                .await?
            }
            TelegramNotifyTarget::UserId(user_id) => {
                self.request(
                    &session,
                    json!({ "@type": "createPrivateChat", "user_id": user_id, "force": false }),
                )
                .await?
            }
            TelegramNotifyTarget::Username(username) => {
                self.request(&session, json!({ "@type": "searchPublicChat", "username": username }))
                    .await?
            }
        };
        if chat.pointer("/type/@type").and_then(Value::as_str) != Some("chatTypePrivate") {
            // Notifications go to people, never to groups or channels.
            return Err(TelegramTransportError::InvalidResponse);
        }
        chat.get("id")
            .and_then(value_as_string)
            .map(wall_e_core::RemoteId::new)
            .transpose()
            .map_err(|_| TelegramTransportError::NativeProtocol)?
            .ok_or(TelegramTransportError::NativeProtocol)
    }

    async fn get_chat(
        &self,
        account_id: &AccountId,
        chat_id: &wall_e_core::RemoteId,
    ) -> Result<TelegramChat, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let response = self
            .request(&session, json!({ "@type": "getChat", "chat_id": chat_id.as_str() }))
            .await?;
        let chat = parse_chat(&response)?;
        if chat.remote_chat_id != *chat_id {
            return Err(TelegramTransportError::InvalidResponse);
        }
        Ok(chat)
    }

    async fn get_own_chat_role(
        &self,
        account_id: &AccountId,
        chat_id: &wall_e_core::RemoteId,
    ) -> Result<TelegramChatRole, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let me = self.request(&session, json!({ "@type": "getMe" })).await?;
        let user_id = me.get("id").and_then(Value::as_i64).filter(|id| *id > 0);
        let user_id = user_id.ok_or(TelegramTransportError::InvalidResponse)?;
        let member = self
            .request(
                &session,
                json!({
                    "@type": "getChatMember",
                    "chat_id": chat_id.as_str(),
                    "member_id": { "@type": "messageSenderUser", "user_id": user_id },
                }),
            )
            .await?;
        Ok(parse_chat_role(&member))
    }

    async fn is_private_chat_with_person(
        &self,
        account_id: &AccountId,
        chat_id: &wall_e_core::RemoteId,
    ) -> Result<bool, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let chat = self
            .request(&session, json!({ "@type": "getChat", "chat_id": chat_id.as_str() }))
            .await?;
        let Some(user_id) = parse_private_chat_user(&chat) else {
            return Ok(false);
        };
        if OFFICIAL_TELEGRAM_USER_IDS.contains(&user_id) {
            return Ok(false);
        }
        let me = self.request(&session, json!({ "@type": "getMe" })).await?;
        let own_id = me.get("id").and_then(Value::as_i64).filter(|id| *id > 0);
        // Saved Messages is the chat with oneself.
        if own_id.ok_or(TelegramTransportError::InvalidResponse)? == user_id {
            return Ok(false);
        }
        let user =
            self.request(&session, json!({ "@type": "getUser", "user_id": user_id })).await?;
        Ok(is_regular_person(&user))
    }

    async fn get_last_read_inbox_message_id(
        &self,
        account_id: &AccountId,
        chat_id: &wall_e_core::RemoteId,
    ) -> Result<i64, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let response = self
            .request(&session, json!({ "@type": "getChat", "chat_id": chat_id.as_str() }))
            .await?;
        parse_last_read_inbox(&response).ok_or(TelegramTransportError::InvalidResponse)
    }

    async fn get_last_read_outbox_message_id(
        &self,
        account_id: &AccountId,
        chat_id: &wall_e_core::RemoteId,
    ) -> Result<i64, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let response = self
            .request(&session, json!({ "@type": "getChat", "chat_id": chat_id.as_str() }))
            .await?;
        parse_last_read_outbox(&response).ok_or(TelegramTransportError::InvalidResponse)
    }

    async fn get_contact_card(
        &self,
        account_id: &AccountId,
        chat_id: &wall_e_core::RemoteId,
    ) -> Result<TelegramContactCard, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let chat = self
            .request(&session, json!({ "@type": "getChat", "chat_id": chat_id.as_str() }))
            .await?;
        if chat.get("@type").and_then(Value::as_str) != Some("chat") {
            return Err(TelegramTransportError::InvalidResponse);
        }
        let mut card =
            TelegramContactCard { username: None, last_message_ms: parse_last_message_ms(&chat) };
        if let Some(user_id) = parse_private_chat_user(&chat) {
            let user =
                self.request(&session, json!({ "@type": "getUser", "user_id": user_id })).await?;
            card.username = parse_username(&user);
        }
        Ok(card)
    }

    async fn list_chat_members(
        &self,
        account_id: &AccountId,
        chat_id: &wall_e_core::RemoteId,
        limit: u32,
    ) -> Result<Vec<TelegramChatMember>, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let limit = limit.clamp(1, MAX_LISTED_MEMBERS);
        // Works for basic groups and supergroups alike.
        let response = self
            .request(
                &session,
                json!({
                    "@type": "searchChatMembers",
                    "chat_id": chat_id.as_str(),
                    "query": "",
                    "limit": limit,
                }),
            )
            .await?;
        let mut members = Vec::new();
        for (user_id, is_admin) in parse_member_ids(&response)? {
            let user =
                self.request(&session, json!({ "@type": "getUser", "user_id": user_id })).await?;
            if let Some(member) = parse_member_user(&user, user_id) {
                members.push(TelegramChatMember { is_admin, ..member });
            }
        }
        Ok(members)
    }

    async fn get_message_viewers(
        &self,
        account_id: &AccountId,
        chat_id: &wall_e_core::RemoteId,
        message_id: &wall_e_core::RemoteId,
    ) -> Result<Vec<i64>, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let message_id = message_id
            .as_str()
            .parse::<i64>()
            .map_err(|_| TelegramTransportError::InvalidResponse)?;
        let response = self
            .request(
                &session,
                json!({
                    "@type": "getMessageViewers",
                    "chat_id": chat_id.as_str(),
                    "message_id": message_id,
                }),
            )
            .await?;
        parse_message_viewers(&response).ok_or(TelegramTransportError::InvalidResponse)
    }

    async fn send_text_with_mentions(
        &self,
        account_id: &AccountId,
        chat_id: &wall_e_core::RemoteId,
        text: &str,
        mentions: &[TelegramMentionSpan],
        reply_to_message_id: Option<&wall_e_core::RemoteId>,
    ) -> Result<(), TelegramTransportError> {
        self.send_formatted(
            account_id,
            &RemoteTarget::Chat(chat_id.clone()),
            text,
            mentions,
            reply_to_message_id,
        )
        .await
    }

    async fn get_message(
        &self,
        account_id: &AccountId,
        chat_id: &wall_e_core::RemoteId,
        message_id: &wall_e_core::RemoteId,
    ) -> Result<TelegramMessage, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        let message_id = message_id
            .as_str()
            .parse::<i64>()
            .map_err(|_| TelegramTransportError::InvalidResponse)?;
        let response = self
            .request(
                &session,
                json!({
                    "@type": "getMessage",
                    "chat_id": chat_id.as_str(),
                    "message_id": message_id,
                }),
            )
            .await?;
        let message = parse_telegram_message(&response)?;
        if message.chat_id != *chat_id {
            return Err(TelegramTransportError::InvalidResponse);
        }
        Ok(message)
    }

    async fn download_file(
        &self,
        account_id: &AccountId,
        file_id: i64,
        max_bytes: u64,
    ) -> Result<Vec<u8>, TelegramTransportError> {
        let Some(session) = self.session(account_id)? else {
            return Err(TelegramTransportError::AuthRequired);
        };
        if !(1..=i64::from(i32::MAX)).contains(&file_id) {
            return Err(TelegramTransportError::MediaUnavailable);
        }
        let result = self.download_file_bytes(&session, file_id, max_bytes).await;
        if result.is_err() {
            let _ = self
                .request(
                    &session,
                    json!({
                        "@type": "cancelDownloadFile",
                        "file_id": file_id,
                        "only_if_pending": false,
                    }),
                )
                .await;
        }
        // TDLib writes downloads to its file directory unencrypted. Remove the
        // local copy whether or not the read succeeded; callers keep the bytes
        // only under the SQLCipher boundary or in a file the user chose.
        let _ = self.request(&session, json!({ "@type": "deleteFile", "file_id": file_id })).await;
        result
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
    /// Starts an asynchronous TDLib download and polls `getFile` between
    /// short requests, so other requests on the session are not blocked for
    /// the duration of the transfer.
    async fn download_file_bytes(
        &self,
        session: &Arc<TdSession>,
        file_id: i64,
        max_bytes: u64,
    ) -> Result<Vec<u8>, TelegramTransportError> {
        let mut file = self
            .request(
                session,
                json!({
                    "@type": "downloadFile",
                    "file_id": file_id,
                    "priority": MEDIA_DOWNLOAD_PRIORITY,
                    "offset": 0,
                    "limit": 0,
                    "synchronous": false,
                }),
            )
            .await?;
        let deadline = Instant::now() + MEDIA_DOWNLOAD_TIMEOUT;
        let mut idle_polls = 0_u32;
        loop {
            match file_download_progress(&file, max_bytes)? {
                FileDownloadProgress::Completed => break,
                FileDownloadProgress::Active => idle_polls = 0,
                FileDownloadProgress::Idle => {
                    idle_polls += 1;
                    if idle_polls > MEDIA_DOWNLOAD_MAX_IDLE_POLLS {
                        return Err(TelegramTransportError::Network);
                    }
                }
            }
            if Instant::now() >= deadline {
                return Err(TelegramTransportError::Timeout);
            }
            tokio::time::sleep(MEDIA_DOWNLOAD_POLL_INTERVAL).await;
            file = self.request(session, json!({ "@type": "getFile", "file_id": file_id })).await?;
        }
        let part = self
            .request(
                session,
                json!({
                    "@type": "readFilePart",
                    "file_id": file_id,
                    "offset": 0,
                    "count": 0,
                }),
            )
            .await?;
        decode_file_part(&part, max_bytes)
    }

    async fn send_text_with_reply(
        &self,
        account_id: &AccountId,
        target: &RemoteTarget,
        text: &str,
        reply_to_message_id: Option<&wall_e_core::RemoteId>,
    ) -> Result<(), TelegramTransportError> {
        self.send_formatted(account_id, target, text, &[], reply_to_message_id).await
    }

    async fn send_formatted(
        &self,
        account_id: &AccountId,
        target: &RemoteTarget,
        text: &str,
        mentions: &[TelegramMentionSpan],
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
                "text": {
                    "@type": "formattedText",
                    "text": text,
                    "entities": mention_entities(text, mentions)?,
                },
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

/// Update kinds read back from the session queue: authorization states (by
/// the authorization flow) and new messages (by `poll_updates`).
fn is_consumed_update(value: &Value) -> bool {
    matches!(
        value.get("@type").and_then(Value::as_str),
        Some("updateAuthorizationState") | Some("updateNewMessage")
    )
}

fn auth_state_from_update(value: &Value) -> Option<TelegramAuthState> {
    auth_snapshot_from_update(value).map(|snapshot| snapshot.state)
}

fn auth_snapshot_from_update(value: &Value) -> Option<TelegramAuthorizationSnapshot> {
    parse_auth_snapshot(value).ok().flatten()
}

fn parse_auth_snapshot(
    value: &Value,
) -> Result<Option<TelegramAuthorizationSnapshot>, TelegramTransportError> {
    if value.get("@type").and_then(Value::as_str) != Some("updateAuthorizationState") {
        return Ok(None);
    }
    let authorization_state = value
        .get("authorization_state")
        .ok_or(TelegramTransportError::MissingAuthorizationField)?;
    let state_kind = authorization_state
        .get("@type")
        .and_then(Value::as_str)
        .ok_or(TelegramTransportError::MissingAuthorizationField)?;
    let state = match state_kind {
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
        _ => return Err(TelegramTransportError::UnknownAuthorizationState),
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
    Ok(Some(TelegramAuthorizationSnapshot {
        state,
        qr_link,
        connection_state: TelegramConnectionState::Disconnected,
    }))
}

fn connection_state_from_update(
    value: &Value,
) -> Result<Option<TelegramConnectionState>, TelegramTransportError> {
    if value.get("@type").and_then(Value::as_str) != Some("updateConnectionState") {
        return Ok(None);
    }
    let state_kind = value
        .pointer("/state/@type")
        .and_then(Value::as_str)
        .ok_or(TelegramTransportError::MissingAuthorizationField)?;
    match state_kind {
        "connectionStateWaitingForNetwork" => Ok(Some(TelegramConnectionState::WaitingForNetwork)),
        "connectionStateConnectingToProxy" => Ok(Some(TelegramConnectionState::ConnectingToProxy)),
        "connectionStateConnecting" => Ok(Some(TelegramConnectionState::Connecting)),
        "connectionStateUpdating" => Ok(Some(TelegramConnectionState::Updating)),
        "connectionStateReady" => Ok(Some(TelegramConnectionState::Ready)),
        _ => Err(TelegramTransportError::UnknownConnectionState),
    }
}

fn parse_account_info(value: &Value) -> Result<TelegramAccountInfo, TelegramTransportError> {
    let user_id =
        value.get("id").and_then(value_as_string).ok_or(TelegramTransportError::NativeProtocol)?;
    let first_name = bounded_text(value.get("first_name"), 256)?;
    let last_name = optional_bounded_text(value.get("last_name"), 256)?;
    let username = optional_bounded_text(value.pointer("/usernames/active_usernames/0"), 64)?
        .or(optional_bounded_text(value.get("username"), 64)?);
    let phone_number = optional_bounded_text(value.get("phone_number"), 32)?;
    Ok(TelegramAccountInfo {
        user_id: wall_e_core::RemoteId::new(user_id)
            .map_err(|_| TelegramTransportError::NativeProtocol)?,
        first_name,
        last_name,
        username,
        phone_number,
        is_premium: value.get("is_premium").and_then(Value::as_bool).unwrap_or(false),
    })
}

fn bounded_text(value: Option<&Value>, max_len: usize) -> Result<String, TelegramTransportError> {
    let text = value.and_then(Value::as_str).ok_or(TelegramTransportError::NativeProtocol)?;
    if text.is_empty() || text.chars().count() > max_len || text.chars().any(char::is_control) {
        return Err(TelegramTransportError::NativeProtocol);
    }
    Ok(text.to_owned())
}

fn optional_bounded_text(
    value: Option<&Value>,
    max_len: usize,
) -> Result<Option<String>, TelegramTransportError> {
    let Some(value) = value else { return Ok(None) };
    if value.is_null() || value.as_str() == Some("") {
        return Ok(None);
    }
    bounded_text(Some(value), max_len).map(Some)
}

/// True for a response correlated to an earlier `walle-N` request than the
/// one currently waiting.
fn is_stale_response(value: &Value, current_extra: &str) -> bool {
    let sequence = |extra: &str| extra.strip_prefix("walle-")?.parse::<u64>().ok();
    match (value.get("@extra").and_then(Value::as_str).and_then(sequence), sequence(current_extra))
    {
        (Some(received), Some(current)) => received < current,
        _ => false,
    }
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

/// Telegram's own accounts: service notifications (login codes, security
/// alerts) and the official Telegram account. They are never answered.
const OFFICIAL_TELEGRAM_USER_IDS: [i64; 2] = [777_000, 42_777];

/// The other user of a `chatTypePrivate` chat; `None` for any other chat
/// type (groups, channels, secret chats) or a malformed reply.
fn parse_private_chat_user(chat: &Value) -> Option<i64> {
    if chat.get("@type").and_then(Value::as_str) != Some("chat")
        || chat.pointer("/type/@type").and_then(Value::as_str) != Some("chatTypePrivate")
    {
        return None;
    }
    chat.pointer("/type/user_id").and_then(Value::as_i64).filter(|id| *id > 0)
}

/// When the last message of a `chat` was sent, in milliseconds.
fn parse_last_message_ms(chat: &Value) -> Option<i64> {
    chat.pointer("/last_message/date")
        .and_then(Value::as_i64)
        .filter(|seconds| *seconds > 0)
        .and_then(|seconds| seconds.checked_mul(1_000))
}

/// The first active public username of a `user`, without "@".
fn parse_username(user: &Value) -> Option<String> {
    if user.get("@type").and_then(Value::as_str) != Some("user") {
        return None;
    }
    let active = user.pointer("/usernames/active_usernames").and_then(Value::as_array);
    let name = active
        .and_then(|names| names.iter().find_map(Value::as_str))
        .or_else(|| user.get("username").and_then(Value::as_str))?;
    let valid = (1..=64).contains(&name.len())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then(|| name.to_owned())
}

/// A `user` that is an ordinary person: not a bot, a deleted or unknown
/// account, or Telegram support.
fn is_regular_person(user: &Value) -> bool {
    user.get("@type").and_then(Value::as_str) == Some("user")
        && user.pointer("/type/@type").and_then(Value::as_str) == Some("userTypeRegular")
        && user.get("is_support").and_then(Value::as_bool) != Some(true)
}

/// `last_read_inbox_message_id` of a `chat` object; TDLib updates it when the
/// account reads the chat on any device. Missing or negative is invalid.
fn parse_last_read_inbox(chat: &Value) -> Option<i64> {
    if chat.get("@type").and_then(Value::as_str) != Some("chat") {
        return None;
    }
    chat.get("last_read_inbox_message_id").and_then(Value::as_i64).filter(|id| *id >= 0)
}

/// Most members listed for a check-in (ADR-0037).
const MAX_LISTED_MEMBERS: u32 = 200;

/// `last_read_outbox_message_id` of a `chat` object: the newest outgoing
/// message the other side has read.
fn parse_last_read_outbox(chat: &Value) -> Option<i64> {
    if chat.get("@type").and_then(Value::as_str) != Some("chat") {
        return None;
    }
    chat.get("last_read_outbox_message_id").and_then(Value::as_i64).filter(|id| *id >= 0)
}

/// User IDs in a `chatMembers` response, without members who left or were
/// banned and without chats (channels posting as a member).
/// User IDs of current members, each with whether they are the owner or an
/// administrator.
fn parse_member_ids(response: &Value) -> Result<Vec<(i64, bool)>, TelegramTransportError> {
    if response.get("@type").and_then(Value::as_str) != Some("chatMembers") {
        return Err(TelegramTransportError::InvalidResponse);
    }
    let members = response
        .get("members")
        .and_then(Value::as_array)
        .ok_or(TelegramTransportError::InvalidResponse)?;
    let mut ids = Vec::new();
    for member in members.iter().take(MAX_LISTED_MEMBERS as usize) {
        if member.pointer("/member_id/@type").and_then(Value::as_str) != Some("messageSenderUser") {
            continue;
        }
        let gone = matches!(
            member.pointer("/status/@type").and_then(Value::as_str),
            Some("chatMemberStatusLeft") | Some("chatMemberStatusBanned")
        ) || (member.pointer("/status/@type").and_then(Value::as_str)
            == Some("chatMemberStatusRestricted")
            && member.pointer("/status/is_member").and_then(Value::as_bool) == Some(false));
        if gone {
            continue;
        }
        let is_admin = matches!(
            member.pointer("/status/@type").and_then(Value::as_str),
            Some("chatMemberStatusCreator") | Some("chatMemberStatusAdministrator")
        );
        if let Some(id) = member.pointer("/member_id/user_id").and_then(Value::as_i64)
            && id > 0
            && !ids.iter().any(|(known, _)| *known == id)
        {
            ids.push((id, is_admin));
        }
    }
    Ok(ids)
}

/// A member's display name and kind from a `user` object; deleted accounts
/// and malformed users are left out.
fn parse_member_user(user: &Value, user_id: i64) -> Option<TelegramChatMember> {
    if user.get("@type").and_then(Value::as_str) != Some("user")
        || user.get("id").and_then(Value::as_i64) != Some(user_id)
    {
        return None;
    }
    let kind = user.pointer("/type/@type").and_then(Value::as_str);
    if kind == Some("userTypeDeleted") {
        return None;
    }
    let first = user.get("first_name").and_then(Value::as_str).unwrap_or_default();
    let last = user.get("last_name").and_then(Value::as_str).unwrap_or_default();
    let mut name: String = format!("{first} {last}")
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(128)
        .collect();
    if name.is_empty() {
        name = format!("User {user_id}");
    }
    Some(TelegramChatMember { user_id, name, is_bot: kind == Some("userTypeBot"), is_admin: false })
}

/// User IDs of a `messageViewers` response.
fn parse_message_viewers(response: &Value) -> Option<Vec<i64>> {
    if response.get("@type").and_then(Value::as_str) != Some("messageViewers") {
        return None;
    }
    let viewers = response.get("viewers")?.as_array()?;
    Some(
        viewers
            .iter()
            .take(1_000)
            .filter_map(|viewer| viewer.get("user_id").and_then(Value::as_i64))
            .filter(|id| *id > 0)
            .collect(),
    )
}

/// TDLib `textEntity` objects for mentions; spans outside the text are
/// refused rather than sent.
fn mention_entities(
    text: &str,
    mentions: &[TelegramMentionSpan],
) -> Result<Vec<Value>, TelegramTransportError> {
    let units = u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX);
    mentions
        .iter()
        .map(|mention| {
            let end = mention.offset.checked_add(mention.length);
            if mention.length == 0 || mention.user_id <= 0 || end.is_none_or(|end| end > units) {
                return Err(TelegramTransportError::InvalidResponse);
            }
            Ok(json!({
                "@type": "textEntity",
                "offset": mention.offset,
                "length": mention.length,
                "type": { "@type": "textEntityTypeMentionName", "user_id": mention.user_id },
            }))
        })
        .collect()
}

/// The role in a `chatMember` response; anything unexpected is `Other`.
fn parse_chat_role(member: &Value) -> TelegramChatRole {
    match member.pointer("/status/@type").and_then(Value::as_str) {
        Some("chatMemberStatusCreator")
            if member.pointer("/status/is_member").and_then(Value::as_bool) != Some(false) =>
        {
            TelegramChatRole::Owner
        }
        Some("chatMemberStatusAdministrator") => TelegramChatRole::Administrator,
        Some("chatMemberStatusMember") => TelegramChatRole::Member,
        _ => TelegramChatRole::Other,
    }
}

const MAX_MENTIONS: usize = 20;
const MAX_USERNAME_CHARS: usize = 32;

/// Mentions in a `formattedText` (message text or caption). Entity offsets
/// count UTF-16 code units of the raw text; malformed entities are skipped.
fn parse_mentions(formatted: Option<&Value>) -> TelegramMentions {
    let mut mentions = TelegramMentions::default();
    let Some(formatted) = formatted else { return mentions };
    let text: Vec<u16> =
        formatted.get("text").and_then(Value::as_str).unwrap_or_default().encode_utf16().collect();
    let entities = formatted.get("entities").and_then(Value::as_array);
    for entity in entities.into_iter().flatten().take(64) {
        if mentions.user_ids.len() + mentions.usernames.len() >= MAX_MENTIONS {
            break;
        }
        match entity.pointer("/type/@type").and_then(Value::as_str) {
            Some("textEntityTypeMentionName") => {
                if let Some(id) = entity.pointer("/type/user_id").and_then(Value::as_i64)
                    && id > 0
                    && !mentions.user_ids.contains(&id)
                {
                    mentions.user_ids.push(id);
                }
            }
            Some("textEntityTypeMention") => {
                let offset = entity.get("offset").and_then(Value::as_u64);
                let length = entity.get("length").and_then(Value::as_u64);
                let (Some(offset), Some(length)) = (offset, length) else { continue };
                let (Ok(offset), Ok(length)) = (usize::try_from(offset), usize::try_from(length))
                else {
                    continue;
                };
                let Some(units) = offset.checked_add(length).and_then(|end| text.get(offset..end))
                else {
                    continue;
                };
                let Ok(mention) = String::from_utf16(units) else { continue };
                let username = mention.trim_start_matches('@').to_ascii_lowercase();
                let valid = !username.is_empty()
                    && username.len() <= MAX_USERNAME_CHARS
                    && username.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if valid && !mentions.usernames.contains(&username) {
                    mentions.usernames.push(username);
                }
            }
            _ => {}
        }
    }
    mentions
}

fn parse_telegram_message(message: &Value) -> Result<TelegramMessage, TelegramTransportError> {
    let ParsedContent { kind, text, media_name, media } =
        parse_message_content(message.get("content"))?;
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
        media,
        reply_to_message_id,
        mentions: parse_mentions(
            message.pointer("/content/text").or_else(|| message.pointer("/content/caption")),
        ),
    })
}

/// Incoming text is untrusted: keep line breaks and tabs, and replace any
/// other control character so one message cannot fail a whole history page.
fn sanitize_message_text(text: &str) -> String {
    text.chars()
        .map(
            |character| {
                if MessageBody::is_allowed_character(character) { character } else { '\u{FFFD}' }
            },
        )
        .collect()
}

/// Upper bound on an inline thumbnail. TDLib's minithumbnails are well under
/// 1 KiB; anything larger is not what TDLib documents and is dropped.
const MAX_MINITHUMBNAIL_BYTES: usize = 16 * 1024;
/// Upper bound on decoded voice-note waveform samples (Telegram sends ~100).
const MAX_WAVEFORM_SAMPLES: usize = 256;

struct ParsedContent {
    kind: TelegramMessageKind,
    text: String,
    media_name: Option<String>,
    media: Option<TelegramMedia>,
}

fn parse_message_content(content: Option<&Value>) -> Result<ParsedContent, TelegramTransportError> {
    let content = content.ok_or(TelegramTransportError::NativeProtocol)?;
    let content_type = content
        .get("@type")
        .and_then(Value::as_str)
        .ok_or(TelegramTransportError::NativeProtocol)?;
    if content_type == "messageText" {
        return Ok(ParsedContent {
            kind: TelegramMessageKind::Text,
            text: content
                .pointer("/text/text")
                .and_then(Value::as_str)
                .map(sanitize_message_text)
                .ok_or(TelegramTransportError::NativeProtocol)?,
            media_name: None,
            media: None,
        });
    }
    let caption = content
        .pointer("/caption/text")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(sanitize_message_text);
    let (kind, label, body_key, file_key) = match content_type {
        "messagePhoto" => (TelegramMessageKind::Photo, "Photo", "photo", ""),
        "messageVoiceNote" => (TelegramMessageKind::Voice, "Voice message", "voice_note", "voice"),
        "messageAudio" => (TelegramMessageKind::Audio, "Audio", "audio", "audio"),
        "messageVideo" => (TelegramMessageKind::Video, "Video", "video", "video"),
        "messageVideoNote" => {
            (TelegramMessageKind::VideoNote, "Video message", "video_note", "video")
        }
        "messageAnimation" => (TelegramMessageKind::Animation, "GIF", "animation", "animation"),
        "messageSticker" => (TelegramMessageKind::Sticker, "Sticker", "sticker", "sticker"),
        "messageDocument" => (TelegramMessageKind::Document, "Document", "document", "document"),
        _ => {
            return Ok(ParsedContent {
                kind: TelegramMessageKind::Unsupported,
                text: format!(
                    "[Unsupported Telegram message: {}]",
                    sanitize_message_text(content_type)
                ),
                media_name: None,
                media: None,
            });
        }
    };
    let body = content.get(body_key);
    let mut media = body.map(|body| parse_media(kind, body, file_key)).unwrap_or_default();
    media.has_caption = caption.is_some();
    let media_name = match kind {
        TelegramMessageKind::Photo => Some("Photo".to_owned()),
        TelegramMessageKind::Sticker => body
            .and_then(|body| body.get("emoji"))
            .and_then(Value::as_str)
            .map(|emoji| format!("Sticker {}", sanitize_message_text(emoji))),
        _ => body
            .and_then(|body| body.get("file_name"))
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(sanitize_message_text),
    };
    Ok(ParsedContent {
        kind,
        text: caption.unwrap_or_else(|| format!("[{label}]")),
        media_name,
        media: Some(media),
    })
}

fn parse_media(kind: TelegramMessageKind, body: &Value, file_key: &str) -> TelegramMedia {
    let number = |value: &Value, key: &str| {
        value.get(key).and_then(Value::as_u64).and_then(|value| u32::try_from(value).ok())
    };
    let text = |key: &str| {
        body.get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(sanitize_message_text)
    };
    let mut media = TelegramMedia {
        file: body.get(file_key).and_then(parse_media_file),
        width: number(body, "width"),
        height: number(body, "height"),
        duration_seconds: number(body, "duration"),
        mime_type: text("mime_type"),
        minithumbnail: body
            .get("minithumbnail")
            .or_else(|| body.get("album_cover_minithumbnail"))
            .and_then(parse_minithumbnail),
        ..TelegramMedia::default()
    };
    match kind {
        TelegramMessageKind::Photo => {
            // The largest size is the full-size image fetched on open.
            let largest = body.get("sizes").and_then(Value::as_array).and_then(|sizes| {
                sizes.iter().max_by_key(|size| {
                    u64::from(number(size, "width").unwrap_or(0))
                        * u64::from(number(size, "height").unwrap_or(0))
                })
            });
            if let Some(size) = largest {
                media.file = size.get("photo").and_then(parse_media_file);
                media.width = number(size, "width");
                media.height = number(size, "height");
            }
        }
        TelegramMessageKind::Voice | TelegramMessageKind::VideoNote => {
            media.waveform = body.get("waveform").and_then(Value::as_str).and_then(decode_waveform);
            if kind == TelegramMessageKind::VideoNote {
                media.width = number(body, "length");
                media.height = media.width;
            }
        }
        TelegramMessageKind::Audio => {
            media.title = text("title");
            media.performer = text("performer");
        }
        _ => {}
    }
    media
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileDownloadProgress {
    Completed,
    Active,
    Idle,
}

/// Classifies a TDLib `file` object during a download. Files that are, or
/// announce that they will be, larger than `max_bytes` are refused.
fn file_download_progress(
    file: &Value,
    max_bytes: u64,
) -> Result<FileDownloadProgress, TelegramTransportError> {
    if file.get("@type").and_then(Value::as_str) != Some("file") {
        return Err(TelegramTransportError::NativeProtocol);
    }
    let size = |key: &str| file.get(key).and_then(Value::as_u64).unwrap_or(0);
    if size("size").max(size("expected_size")) > max_bytes
        || file.pointer("/local/downloaded_size").and_then(Value::as_u64).unwrap_or(0) > max_bytes
    {
        return Err(TelegramTransportError::MediaTooLarge);
    }
    let flag = |pointer: &str| file.pointer(pointer).and_then(Value::as_bool).unwrap_or(false);
    if flag("/local/is_downloading_completed") {
        return Ok(FileDownloadProgress::Completed);
    }
    if flag("/local/is_downloading_active") {
        return Ok(FileDownloadProgress::Active);
    }
    if file.pointer("/local/can_be_downloaded").and_then(Value::as_bool) == Some(false) {
        return Err(TelegramTransportError::MediaUnavailable);
    }
    Ok(FileDownloadProgress::Idle)
}

/// Decodes a `readFilePart` response. Older TDLib returns `filePart`, newer
/// versions return `data`; both carry base64 bytes in `data`.
fn decode_file_part(value: &Value, max_bytes: u64) -> Result<Vec<u8>, TelegramTransportError> {
    if !matches!(value.get("@type").and_then(Value::as_str), Some("filePart" | "data")) {
        return Err(TelegramTransportError::NativeProtocol);
    }
    let data =
        value.get("data").and_then(Value::as_str).ok_or(TelegramTransportError::NativeProtocol)?;
    if data.len() as u64 > max_bytes.div_ceil(3).saturating_mul(4) {
        return Err(TelegramTransportError::MediaTooLarge);
    }
    let bytes = STANDARD.decode(data).map_err(|_| TelegramTransportError::NativeProtocol)?;
    if bytes.is_empty() {
        return Err(TelegramTransportError::MediaUnavailable);
    }
    if bytes.len() as u64 > max_bytes {
        return Err(TelegramTransportError::MediaTooLarge);
    }
    Ok(bytes)
}

fn parse_media_file(file: &Value) -> Option<TelegramMediaFile> {
    let file_id = file.get("id").and_then(Value::as_i64).filter(|id| *id > 0)?;
    let size = |key: &str| file.get(key).and_then(Value::as_u64).filter(|size| *size > 0);
    Some(TelegramMediaFile { file_id, size_bytes: size("size").or_else(|| size("expected_size")) })
}

fn parse_minithumbnail(value: &Value) -> Option<TelegramMinithumbnail> {
    let dimension = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .filter(|value| (1..=320).contains(value))
    };
    let data = value.get("data").and_then(Value::as_str)?;
    if data.len() > MAX_MINITHUMBNAIL_BYTES.div_ceil(3) * 4 {
        return None;
    }
    let bytes = STANDARD.decode(data).ok()?;
    // Only a JPEG is rendered; the UI builds a data:image/jpeg URL from it.
    if bytes.len() > MAX_MINITHUMBNAIL_BYTES || !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return None;
    }
    Some(TelegramMinithumbnail {
        width: dimension("width")?,
        height: dimension("height")?,
        jpeg_base64: STANDARD.encode(bytes),
    })
}

/// TDLib packs voice-note amplitudes as 5-bit values, least significant bit
/// first. Returns at most `MAX_WAVEFORM_SAMPLES` samples in 0..=31.
fn decode_waveform(data: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(data).ok()?;
    let count = (bytes.len() * 8 / 5).min(MAX_WAVEFORM_SAMPLES);
    let samples: Vec<u8> = (0..count)
        .map(|index| {
            let bit = index * 5;
            let low = u16::from(bytes[bit / 8]);
            let high = bytes.get(bit / 8 + 1).copied().map(u16::from).unwrap_or(0);
            (((high << 8 | low) >> (bit % 8)) & 0x1F) as u8
        })
        .collect();
    (!samples.is_empty()).then_some(samples)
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
        photo: value.get("photo").and_then(parse_chat_photo),
    })
}

/// Maps TDLib `chatPhotoInfo`. A malformed photo is dropped so the chat still
/// lists with its initials.
fn parse_chat_photo(value: &Value) -> Option<TelegramChatPhoto> {
    let small = value.get("small")?;
    let small_file_id = parse_media_file(small)?.file_id;
    let unique_id = small
        .pointer("/remote/unique_id")
        .and_then(Value::as_str)
        .filter(|id| {
            (1..=128).contains(&id.len())
                && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
        .map(ToOwned::to_owned);
    Some(TelegramChatPhoto {
        small_file_id,
        unique_id,
        minithumbnail: value.get("minithumbnail").and_then(parse_minithumbnail),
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
        _ => TelegramTransportError::TdlibErrorResponse,
    }
}

fn sanitized_tdlib_error_category(code: Option<i64>, message: Option<&str>) -> &'static str {
    if message.is_some_and(|value| value.starts_with("FLOOD_WAIT_")) {
        return "flood_wait";
    }
    match code {
        Some(401) => "authorization_or_database_key_rejected",
        Some(403) => "permission_denied",
        Some(429) => "rate_limited",
        Some(_) => "tdlib_error",
        None => "tdlib_error_without_code",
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

#[cfg(unix)]
fn restrict_directory(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

// Windows has no Unix mode bits; the data directory stays under the user's
// profile, so there is nothing to tighten here.
#[cfg(not(unix))]
fn restrict_directory(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn mentions_use_utf16_offsets_and_skip_bad_entities() {
        // "Салом 👋 @Obiljon_Dev va Ali": the emoji is two UTF-16 units.
        let text = "Салом 👋 @Obiljon_Dev va Ali";
        let at = text.encode_utf16().take_while(|unit| *unit != u16::from(b'@')).count();
        let formatted = json!({
            "text": text,
            "entities": [
                { "offset": at, "length": 12, "type": { "@type": "textEntityTypeMention" } },
                { "offset": 25, "length": 3,
                  "type": { "@type": "textEntityTypeMentionName", "user_id": 777 } },
                { "offset": 1000, "length": 5, "type": { "@type": "textEntityTypeMention" } },
                { "offset": 0, "length": 3, "type": { "@type": "textEntityTypeBold" } },
                { "offset": 0, "length": 5, "type": { "@type": "textEntityTypeMention" } }
            ]
        });
        let mentions = parse_mentions(Some(&formatted));
        assert_eq!(mentions.usernames, vec!["obiljon_dev".to_owned()]);
        assert_eq!(mentions.user_ids, vec![777]);
        assert!(mentions.includes(1, Some("@OBILJON_dev")));
        assert!(mentions.includes(777, None));
        assert!(!mentions.includes(1, Some("someone")));
        assert_eq!(parse_mentions(None), TelegramMentions::default());
    }

    #[test]
    fn only_private_chats_with_regular_people_count_as_persons() {
        let chat = |kind: Value| parse_private_chat_user(&json!({ "@type": "chat", "type": kind }));
        assert_eq!(chat(json!({ "@type": "chatTypePrivate", "user_id": 42 })), Some(42));
        assert_eq!(chat(json!({ "@type": "chatTypePrivate", "user_id": 0 })), None);
        assert_eq!(chat(json!({ "@type": "chatTypeSecret", "user_id": 42 })), None);
        assert_eq!(chat(json!({ "@type": "chatTypeBasicGroup" })), None);
        assert_eq!(chat(json!({ "@type": "chatTypeSupergroup", "is_channel": true })), None);
        assert_eq!(parse_private_chat_user(&json!({ "@type": "error" })), None);

        let user = |kind: &str, support: bool| {
            is_regular_person(&json!({
                "@type": "user", "type": { "@type": kind }, "is_support": support
            }))
        };
        assert!(user("userTypeRegular", false));
        assert!(!user("userTypeRegular", true));
        assert!(!user("userTypeBot", false));
        assert!(!user("userTypeDeleted", false));
        assert!(!user("userTypeUnknown", false));
        assert!(!is_regular_person(&json!({ "@type": "error" })));
        assert!(OFFICIAL_TELEGRAM_USER_IDS.contains(&777_000));
    }

    #[test]
    fn contact_cards_are_parsed_strictly() {
        let chat = json!({"@type": "chat", "last_message": {"date": 1_765_000_000}});
        assert_eq!(parse_last_message_ms(&chat), Some(1_765_000_000_000));
        assert_eq!(parse_last_message_ms(&json!({"@type": "chat"})), None);
        let user = json!({"@type": "user", "usernames": {"active_usernames": ["aziz_k", "other"]}});
        assert_eq!(parse_username(&user).as_deref(), Some("aziz_k"));
        let legacy = json!({"@type": "user", "username": "vali"});
        assert_eq!(parse_username(&legacy).as_deref(), Some("vali"));
        let bad = json!({"@type": "user", "usernames": {"active_usernames": ["no spaces!"]}});
        assert_eq!(parse_username(&bad), None);
        assert_eq!(parse_username(&json!({"@type": "chat", "username": "x"})), None);
    }

    #[test]
    fn check_in_responses_are_parsed_strictly() {
        let chat = json!({ "@type": "chat", "last_read_outbox_message_id": 77 });
        assert_eq!(parse_last_read_outbox(&chat), Some(77));
        assert_eq!(parse_last_read_outbox(&json!({ "@type": "error" })), None);

        let members = json!({
            "@type": "chatMembers",
            "total_count": 5,
            "members": [
                { "member_id": { "@type": "messageSenderUser", "user_id": 11 },
                  "status": { "@type": "chatMemberStatusMember" } },
                { "member_id": { "@type": "messageSenderUser", "user_id": 12 },
                  "status": { "@type": "chatMemberStatusLeft" } },
                { "member_id": { "@type": "messageSenderChat", "chat_id": -100 },
                  "status": { "@type": "chatMemberStatusMember" } },
                { "member_id": { "@type": "messageSenderUser", "user_id": 13 },
                  "status": { "@type": "chatMemberStatusRestricted", "is_member": false } },
                { "member_id": { "@type": "messageSenderUser", "user_id": 14 },
                  "status": { "@type": "chatMemberStatusAdministrator" } },
                { "member_id": { "@type": "messageSenderUser", "user_id": 11 },
                  "status": { "@type": "chatMemberStatusMember" } },
            ],
        });
        assert_eq!(parse_member_ids(&members).unwrap(), vec![(11, false), (14, true)]);
        let creator = json!({ "@type": "chatMembers", "members": [
            { "member_id": { "@type": "messageSenderUser", "user_id": 21 },
              "status": { "@type": "chatMemberStatusCreator" } } ] });
        assert_eq!(parse_member_ids(&creator).unwrap(), vec![(21, true)]);
        assert!(parse_member_ids(&json!({ "@type": "error" })).is_err());

        let user = |id: i64, kind: &str, first: &str| {
            json!({ "@type": "user", "id": id, "first_name": first, "last_name": "",
                    "type": { "@type": kind } })
        };
        assert_eq!(
            parse_member_user(&user(11, "userTypeRegular", "Aziz\n"), 11),
            Some(TelegramChatMember {
                user_id: 11,
                name: "Aziz".to_owned(),
                is_bot: false,
                is_admin: false
            })
        );
        assert!(parse_member_user(&user(15, "userTypeBot", "Bot"), 15).unwrap().is_bot);
        assert_eq!(parse_member_user(&user(16, "userTypeDeleted", ""), 16), None);
        assert_eq!(
            parse_member_user(&user(17, "userTypeRegular", ""), 17).unwrap().name,
            "User 17"
        );
        assert_eq!(parse_member_user(&user(18, "userTypeRegular", "X"), 19), None);

        let viewers = json!({ "@type": "messageViewers", "viewers": [
            { "user_id": 11, "view_date": 1 }, { "user_id": -3, "view_date": 1 } ] });
        assert_eq!(parse_message_viewers(&viewers), Some(vec![11]));
        assert_eq!(parse_message_viewers(&json!({ "@type": "error" })), None);

        let entities = mention_entities(
            "Hi Aziz",
            &[TelegramMentionSpan { offset: 3, length: 4, user_id: 11 }],
        )
        .unwrap();
        assert_eq!(entities[0]["type"]["user_id"], 11);
        assert!(
            mention_entities("Hi", &[TelegramMentionSpan { offset: 1, length: 4, user_id: 11 }])
                .is_err()
        );
        assert!(mention_entities("Hi", &[]).unwrap().is_empty());
    }

    #[test]
    fn last_read_inbox_comes_from_the_chat_object() {
        let chat = |value: Value| {
            parse_last_read_inbox(&json!({ "@type": "chat", "last_read_inbox_message_id": value }))
        };
        assert_eq!(chat(json!(1_048_576)), Some(1_048_576));
        assert_eq!(chat(json!(0)), Some(0));
        assert_eq!(chat(json!(-1)), None);
        assert_eq!(chat(json!("12")), None);
        assert_eq!(parse_last_read_inbox(&json!({ "@type": "chat" })), None);
        assert_eq!(
            parse_last_read_inbox(&json!({ "@type": "error", "last_read_inbox_message_id": 5 })),
            None
        );
    }

    #[test]
    fn chat_roles_map_member_statuses() {
        let role = |status: Value| parse_chat_role(&json!({ "status": status }));
        assert_eq!(
            role(json!({ "@type": "chatMemberStatusCreator", "is_member": true })),
            TelegramChatRole::Owner
        );
        assert_eq!(
            role(json!({ "@type": "chatMemberStatusCreator", "is_member": false })),
            TelegramChatRole::Other
        );
        assert_eq!(
            role(json!({ "@type": "chatMemberStatusAdministrator" })),
            TelegramChatRole::Administrator
        );
        assert_eq!(role(json!({ "@type": "chatMemberStatusMember" })), TelegramChatRole::Member);
        assert_eq!(role(json!({ "@type": "chatMemberStatusLeft" })), TelegramChatRole::Other);
        assert_eq!(parse_chat_role(&json!({})), TelegramChatRole::Other);
        assert!(TelegramChatRole::Administrator.is_owner_or_admin());
        assert!(!TelegramChatRole::Member.is_owner_or_admin());
    }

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
            // temp_dir() is absolute on every platform; "/..." is not absolute on
            // Windows and would fail validation before the library load is tried.
            library_path: std::env::temp_dir().join("definitely-not-a-tdlib-library"),
            session_root: std::env::temp_dir().join("walle-native-test"),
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
    fn initialization_discards_only_the_stale_tdlib_parameters_state() {
        let session = TdSession::new(
            fake_library(fake_create),
            PathBuf::from("/tmp/walle-native-parser-test"),
            32,
        )
        .unwrap();
        session
            .push_update(json!({
                "@type": "updateAuthorizationState",
                "authorization_state": {
                    "@type": "authorizationStateWaitTdlibParameters"
                }
            }))
            .unwrap();
        session
            .push_update(json!({
                "@type": "updateAuthorizationState",
                "authorization_state": { "@type": "authorizationStateWaitPhoneNumber" }
            }))
            .unwrap();

        session.discard_auth_state(TelegramAuthState::WaitTdlibParameters).unwrap();

        assert_eq!(
            session.queued_auth_snapshot().unwrap().map(|snapshot| snapshot.state),
            Some(TelegramAuthState::WaitPhoneNumber)
        );
    }

    #[test]
    fn startup_update_burst_does_not_fill_the_session_queue() {
        // Regression: TDLib's startup burst of unconsumed updates filled the
        // 32-slot queue and failed initialization with NativeProtocol.
        let session = TdSession::new(
            fake_library(fake_create),
            PathBuf::from("/tmp/walle-native-queue-test"),
            32,
        )
        .unwrap();
        for index in 0..500 {
            for kind in ["updateOption", "updateUser", "updateNewChat", "updateChatLastMessage"] {
                session.push_update(json!({ "@type": kind, "name": index })).unwrap();
            }
        }
        session
            .push_update(json!({
                "@type": "updateAuthorizationState",
                "authorization_state": { "@type": "authorizationStateWaitPhoneNumber" }
            }))
            .unwrap();
        session.push_update(json!({ "@type": "updateNewMessage", "message": {} })).unwrap();

        assert_eq!(
            session.queued_auth_snapshot().unwrap().map(|snapshot| snapshot.state),
            Some(TelegramAuthState::WaitPhoneNumber)
        );
        let kinds: Vec<_> = session
            .drain_updates()
            .unwrap()
            .into_iter()
            .map(|update| update["@type"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(kinds, vec!["updateAuthorizationState", "updateNewMessage"]);
    }

    #[test]
    fn multi_line_and_control_character_messages_parse() {
        // Regression: MessageBody rejected '\n', so one multi-line message
        // failed the entire getChatHistory page.
        let message = |text: &str| {
            json!({
                "id": 7, "chat_id": 42, "date": 1_700_000_000, "is_outgoing": false,
                "sender_id": { "@type": "messageSenderUser", "user_id": 9 },
                "content": { "@type": "messageText", "text": { "text": text } },
            })
        };
        let parsed = parse_telegram_message(&message("line one\nline two\tend")).unwrap();
        assert_eq!(parsed.text.as_str(), "line one\nline two\tend");
        let parsed = parse_telegram_message(&message("bell\u{7}esc\u{1b}")).unwrap();
        assert_eq!(parsed.text.as_str(), "bell\u{FFFD}esc\u{FFFD}");
    }

    fn media_message(content: Value) -> Value {
        json!({
            "id": 8, "chat_id": 42, "date": 1_700_000_000, "is_outgoing": false,
            "sender_id": { "@type": "messageSenderUser", "user_id": 9 },
            "content": content,
        })
    }

    // Synthetic JPEG header bytes (FF D8 FF E0 00 10); not a real image.
    const SYNTHETIC_JPEG_BASE64: &str = "/9j/4AAQ";

    #[test]
    fn photo_carries_inline_thumbnail_and_largest_size() {
        let parsed = parse_telegram_message(&media_message(json!({
            "@type": "messagePhoto",
            "caption": { "text": "" },
            "photo": {
                "minithumbnail": { "width": 40, "height": 30, "data": SYNTHETIC_JPEG_BASE64 },
                "sizes": [
                    { "type": "m", "width": 320, "height": 240,
                      "photo": { "id": 11, "size": 9_000, "expected_size": 9_000 } },
                    { "type": "y", "width": 1280, "height": 960,
                      "photo": { "id": 12, "size": 0, "expected_size": 150_000 } },
                    { "type": "s", "width": 90, "height": 68,
                      "photo": { "id": 10, "size": 1_000 } }
                ]
            }
        })))
        .unwrap();
        assert_eq!(parsed.kind, TelegramMessageKind::Photo);
        assert_eq!(parsed.text.as_str(), "[Photo]");
        let media = parsed.media.unwrap();
        assert!(!media.has_caption);
        assert_eq!(media.file, Some(TelegramMediaFile { file_id: 12, size_bytes: Some(150_000) }));
        assert_eq!((media.width, media.height), (Some(1280), Some(960)));
        assert_eq!(
            media.minithumbnail,
            Some(TelegramMinithumbnail {
                width: 40,
                height: 30,
                jpeg_base64: SYNTHETIC_JPEG_BASE64.to_owned(),
            })
        );
    }

    #[test]
    fn voice_note_carries_duration_size_and_decoded_waveform() {
        // Samples [31, 0, 17, 5] packed LSB-first as 5-bit values.
        let parsed = parse_telegram_message(&media_message(json!({
            "@type": "messageVoiceNote",
            "caption": { "text": "listen" },
            "voice_note": {
                "duration": 7, "waveform": "H8QC", "mime_type": "audio/ogg",
                "voice": { "id": 21, "size": 12_345 }
            }
        })))
        .unwrap();
        assert_eq!(parsed.kind, TelegramMessageKind::Voice);
        assert_eq!(parsed.text.as_str(), "listen");
        let media = parsed.media.unwrap();
        assert!(media.has_caption);
        assert_eq!(media.duration_seconds, Some(7));
        assert_eq!(media.mime_type.as_deref(), Some("audio/ogg"));
        assert_eq!(media.file, Some(TelegramMediaFile { file_id: 21, size_bytes: Some(12_345) }));
        assert_eq!(media.waveform, Some(vec![31, 0, 17, 5]));
    }

    #[test]
    fn audio_video_sticker_and_document_map_to_labeled_metadata() {
        let audio = parse_telegram_message(&media_message(json!({
            "@type": "messageAudio",
            "audio": { "duration": 200, "title": "Synthetic song", "performer": "Fixture band",
                       "file_name": "song.mp3", "mime_type": "audio/mpeg",
                       "audio": { "id": 31, "size": 4_000_000 } }
        })))
        .unwrap();
        assert_eq!((audio.kind, audio.text.as_str()), (TelegramMessageKind::Audio, "[Audio]"));
        assert_eq!(audio.media_name.as_deref(), Some("song.mp3"));
        let media = audio.media.unwrap();
        assert_eq!(media.title.as_deref(), Some("Synthetic song"));
        assert_eq!(media.performer.as_deref(), Some("Fixture band"));
        assert_eq!(media.duration_seconds, Some(200));

        let video = parse_telegram_message(&media_message(json!({
            "@type": "messageVideo",
            "video": { "duration": 12, "width": 640, "height": 360,
                       "video": { "id": 41, "size": 900_000 } }
        })))
        .unwrap();
        assert_eq!((video.kind, video.text.as_str()), (TelegramMessageKind::Video, "[Video]"));
        assert_eq!(video.media.unwrap().duration_seconds, Some(12));

        let sticker = parse_telegram_message(&media_message(json!({
            "@type": "messageSticker",
            "sticker": { "emoji": "🙂", "width": 512, "height": 512,
                         "sticker": { "id": 51, "size": 20_000 } }
        })))
        .unwrap();
        assert_eq!(sticker.kind, TelegramMessageKind::Sticker);
        assert_eq!(sticker.text.as_str(), "[Sticker]");
        assert_eq!(sticker.media_name.as_deref(), Some("Sticker 🙂"));

        let document = parse_telegram_message(&media_message(json!({
            "@type": "messageDocument",
            "caption": { "text": "report attached" },
            "document": { "file_name": "report.pdf", "mime_type": "application/pdf",
                          "document": { "id": 61, "size": 50_000 } }
        })))
        .unwrap();
        assert_eq!(document.kind, TelegramMessageKind::Document);
        assert_eq!(document.text.as_str(), "report attached");
        assert_eq!(document.media_name.as_deref(), Some("report.pdf"));
    }

    #[test]
    fn malformed_media_metadata_degrades_without_failing_the_message() {
        // Oversized, non-JPEG and non-base64 thumbnails are dropped; a
        // missing body or file still yields a labeled placeholder message.
        let oversized = STANDARD.encode([0xFF_u8; MAX_MINITHUMBNAIL_BYTES + 1]);
        for data in [oversized.as_str(), "AAAA", "not base64!"] {
            let parsed = parse_telegram_message(&media_message(json!({
                "@type": "messagePhoto",
                "photo": { "minithumbnail": { "width": 40, "height": 30, "data": data },
                           "sizes": "not-an-array" }
            })))
            .unwrap();
            let media = parsed.media.unwrap();
            assert_eq!(media.minithumbnail, None);
            assert_eq!(media.file, None);
        }
        let parsed = parse_telegram_message(&media_message(json!({
            "@type": "messageVoiceNote",
            "voice_note": { "duration": -1, "waveform": 5, "voice": { "id": 0 } }
        })))
        .unwrap();
        assert_eq!(parsed.text.as_str(), "[Voice message]");
        assert_eq!(parsed.media.unwrap(), TelegramMedia::default());
        let parsed =
            parse_telegram_message(&media_message(json!({ "@type": "messageVideo" }))).unwrap();
        assert_eq!(parsed.text.as_str(), "[Video]");
        let parsed =
            parse_telegram_message(&media_message(json!({ "@type": "messagePoll\u{1b}" })))
                .unwrap();
        assert_eq!(parsed.kind, TelegramMessageKind::Unsupported);
    }

    #[test]
    fn waveform_decoding_is_bounded() {
        let long = STANDARD.encode(vec![0xFF_u8; 4_096]);
        assert_eq!(decode_waveform(&long).unwrap().len(), MAX_WAVEFORM_SAMPLES);
        assert!(decode_waveform(&long).unwrap().iter().all(|sample| *sample == 31));
        assert_eq!(decode_waveform(""), None);
    }

    #[test]
    fn full_queue_evicts_oldest_message_update_instead_of_failing() {
        // Regression: with no consumer draining updateNewMessage, the 33rd
        // incoming message failed whichever request read it (NativeProtocol)
        // and every later request then failed on its abandoned response.
        let session = TdSession::new(
            fake_library(fake_create),
            PathBuf::from("/tmp/walle-native-queue-evict-test"),
            4,
        )
        .unwrap();
        session
            .push_update(json!({
                "@type": "updateAuthorizationState",
                "authorization_state": { "@type": "authorizationStateReady" }
            }))
            .unwrap();
        for index in 0..10 {
            session
                .push_update(json!({ "@type": "updateNewMessage", "message": { "id": index } }))
                .unwrap();
        }

        assert_eq!(
            session.queued_auth_snapshot().unwrap().map(|snapshot| snapshot.state),
            Some(TelegramAuthState::Ready)
        );
        let ids: Vec<_> = session
            .drain_message_updates()
            .unwrap()
            .into_iter()
            .map(|update| update["message"]["id"].as_i64().unwrap())
            .collect();
        assert_eq!(ids, vec![7, 8, 9]);
        // The authorization state was left in place for the auth flow.
        assert_eq!(
            session.queued_auth_snapshot().unwrap().map(|snapshot| snapshot.state),
            Some(TelegramAuthState::Ready)
        );
    }

    #[test]
    fn responses_to_abandoned_requests_are_recognized_as_stale() {
        assert!(is_stale_response(&json!({ "@type": "ok", "@extra": "walle-3" }), "walle-4"));
        assert!(!is_stale_response(&json!({ "@type": "ok", "@extra": "walle-4" }), "walle-4"));
        assert!(!is_stale_response(&json!({ "@type": "ok", "@extra": "walle-9" }), "walle-4"));
        assert!(!is_stale_response(&json!({ "@type": "ok", "@extra": "other-1" }), "walle-4"));
        assert!(!is_stale_response(&json!({ "@type": "ok" }), "walle-4"));
    }

    #[test]
    fn account_initialization_reuses_the_registered_client() {
        let session_root =
            std::env::temp_dir().join(format!("walle-native-session-reuse-{}", std::process::id()));
        let transport = NativeTdJsonTransport {
            library: fake_library(fake_create),
            config: NativeTdJsonTransportConfig {
                library_path: PathBuf::from("/tmp/synthetic-tdjson.so"),
                session_root: session_root.clone(),
                request_timeout: Duration::from_secs(1),
                queue_capacity: 32,
            },
            sessions: Mutex::new(BTreeMap::new()),
            initialization: Mutex::new(BTreeMap::new()),
        };
        let account_id = AccountId::new("telegram-reuse").unwrap();

        let first = transport.session_or_create(&account_id).unwrap();
        let second = transport.session_or_create(&account_id).unwrap();

        assert!(Arc::ptr_eq(&first, &second));
        let diagnostics = transport.initialization_diagnostics(&account_id).unwrap().unwrap();
        assert_eq!(diagnostics.stage, "managed_client_registered");
        assert!(diagnostics.client_registered);
        let _ = std::fs::remove_dir_all(session_root);
    }

    #[test]
    fn initialization_diagnostics_keep_only_safe_tdlib_error_categories() {
        assert_eq!(
            sanitized_tdlib_error_category(Some(401), Some("DATABASE_ENCRYPTION_KEY_INVALID")),
            "authorization_or_database_key_rejected"
        );
        assert_eq!(sanitized_tdlib_error_category(Some(429), Some("FLOOD_WAIT_7")), "flood_wait");
        assert_eq!(
            sanitized_tdlib_error_category(None, Some("secret-looking payload")),
            "tdlib_error_without_code"
        );
    }

    #[tokio::test]
    async fn disconnect_removes_registry_even_when_session_is_already_closed() {
        let session_root =
            std::env::temp_dir().join(format!("walle-native-disconnect-{}", std::process::id()));
        let transport = NativeTdJsonTransport {
            library: fake_library(fake_create),
            config: NativeTdJsonTransportConfig {
                library_path: PathBuf::from("/tmp/synthetic-tdjson.so"),
                session_root: session_root.clone(),
                request_timeout: Duration::from_secs(1),
                queue_capacity: 32,
            },
            sessions: Mutex::new(BTreeMap::new()),
            initialization: Mutex::new(BTreeMap::new()),
        };
        let account_id = AccountId::new("telegram-disconnect").unwrap();
        let session = transport.session_or_create(&account_id).unwrap();
        session.closed.store(true, Ordering::Release);

        transport.disconnect(&account_id).await.unwrap();

        assert!(!transport.has_session(&account_id).unwrap());
        assert!(
            !transport
                .initialization_diagnostics(&account_id)
                .unwrap()
                .expect("diagnostics should remain available")
                .client_registered
        );
        let _ = std::fs::remove_dir_all(session_root);
    }

    #[test]
    fn invalid_authorization_updates_are_classified_without_exposing_payloads() {
        let missing_state = json!({ "@type": "updateAuthorizationState" });
        assert_eq!(
            parse_auth_snapshot(&missing_state),
            Err(TelegramTransportError::MissingAuthorizationField)
        );

        let unknown_state = json!({
            "@type": "updateAuthorizationState",
            "authorization_state": { "@type": "authorizationStateFuture" }
        });
        assert_eq!(
            parse_auth_snapshot(&unknown_state),
            Err(TelegramTransportError::UnknownAuthorizationState)
        );
    }

    #[test]
    fn connection_states_are_observed_without_becoming_authorized() {
        let value = json!({
            "@type": "updateConnectionState",
            "state": { "@type": "connectionStateConnecting" }
        });
        assert_eq!(
            connection_state_from_update(&value),
            Ok(Some(TelegramConnectionState::Connecting))
        );
        assert_eq!(auth_state_from_update(&value), None);

        let unknown = json!({
            "@type": "updateConnectionState",
            "state": { "@type": "connectionStateFuture" }
        });
        assert_eq!(
            connection_state_from_update(&unknown),
            Err(TelegramTransportError::UnknownConnectionState)
        );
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
        assert_eq!(
            map_tdlib_error(
                &json!({ "@type": "error", "code": 400, "message": "PHONE_CODE_INVALID" })
            ),
            TelegramTransportError::TdlibErrorResponse
        );
    }

    #[test]
    fn chat_parser_maps_every_tdlib_chat_type_to_a_normalized_kind() {
        let chat = |id: Value, chat_type: Value| {
            json!({ "@type": "chat", "id": id, "title": "Synthetic", "type": chat_type,
                    "unread_count": 4 })
        };
        let cases = [
            (json!({ "@type": "chatTypePrivate", "user_id": 1 }), ChatKind::Direct),
            (json!({ "@type": "chatTypeSecret", "secret_chat_id": 2 }), ChatKind::Direct),
            (json!({ "@type": "chatTypeBasicGroup", "basic_group_id": 3 }), ChatKind::Group),
            (
                json!({ "@type": "chatTypeSupergroup", "supergroup_id": 4, "is_channel": false }),
                ChatKind::Group,
            ),
            (
                json!({ "@type": "chatTypeSupergroup", "supergroup_id": 5, "is_channel": true }),
                ChatKind::Channel,
            ),
            (json!({ "@type": "chatTypeFutureUnknown" }), ChatKind::Unknown),
        ];
        for (chat_type, expected) in cases {
            let parsed = parse_chat(&chat(json!(-1_001_234_567_890_i64), chat_type)).unwrap();
            assert_eq!(parsed.kind, expected);
            assert_eq!(parsed.remote_chat_id.as_str(), "-1001234567890");
            assert_eq!(parsed.title.as_str(), "Synthetic");
            assert_eq!(parsed.unread_count, 4);
        }

        let string_id =
            parse_chat(&chat(json!("777"), json!({ "@type": "chatTypePrivate" }))).unwrap();
        assert_eq!(string_id.remote_chat_id.as_str(), "777");

        let no_unread = parse_chat(&json!({ "id": 8, "title": "Synthetic",
                                            "type": { "@type": "chatTypePrivate" } }))
        .unwrap();
        assert_eq!(no_unread.unread_count, 0);

        assert_eq!(
            parse_chat(&json!({ "id": 9, "type": { "@type": "chatTypePrivate" } })),
            Err(TelegramTransportError::NativeProtocol)
        );
        assert_eq!(
            parse_chat(&json!({ "title": "No id", "type": { "@type": "chatTypePrivate" } })),
            Err(TelegramTransportError::NativeProtocol)
        );
    }

    #[test]
    fn account_info_parser_keeps_optional_fields_optional_and_bounds_text() {
        let user = json!({
            "id": 1001,
            "first_name": "Synthetic",
            "last_name": null,
            "usernames": { "active_usernames": ["synthetic_user"] },
            "phone_number": "",
            "is_premium": true
        });
        let info = parse_account_info(&user).unwrap();
        assert_eq!(info.user_id.as_str(), "1001");
        assert_eq!(info.username.as_deref(), Some("synthetic_user"));
        assert_eq!(info.last_name, None);
        assert_eq!(info.phone_number, None);
        assert!(info.is_premium);

        let invalid = json!({ "id": 1001, "first_name": "bad\nname" });
        assert_eq!(parse_account_info(&invalid), Err(TelegramTransportError::NativeProtocol));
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

    #[test]
    fn file_download_progress_is_classified_and_bounded() {
        let file = |local: Value, size: u64| json!({ "@type": "file", "id": 5, "size": size, "expected_size": size, "local": local });
        assert_eq!(
            file_download_progress(&file(json!({ "is_downloading_completed": true }), 10), 100),
            Ok(FileDownloadProgress::Completed)
        );
        assert_eq!(
            file_download_progress(&file(json!({ "is_downloading_active": true }), 10), 100),
            Ok(FileDownloadProgress::Active)
        );
        assert_eq!(
            file_download_progress(&file(json!({ "can_be_downloaded": true }), 10), 100),
            Ok(FileDownloadProgress::Idle)
        );
        assert_eq!(
            file_download_progress(&file(json!({ "can_be_downloaded": false }), 10), 100),
            Err(TelegramTransportError::MediaUnavailable)
        );
        assert_eq!(
            file_download_progress(&file(json!({ "is_downloading_active": true }), 101), 100),
            Err(TelegramTransportError::MediaTooLarge)
        );
        assert_eq!(
            file_download_progress(&json!({ "@type": "error" }), 100),
            Err(TelegramTransportError::NativeProtocol)
        );
    }

    #[test]
    fn file_parts_decode_both_response_shapes_and_enforce_limits() {
        let encoded = STANDARD.encode([1_u8, 2, 3, 4]);
        assert_eq!(
            decode_file_part(&json!({ "@type": "filePart", "data": encoded }), 10),
            Ok(vec![1, 2, 3, 4])
        );
        assert_eq!(
            decode_file_part(&json!({ "@type": "data", "data": encoded }), 10),
            Ok(vec![1, 2, 3, 4])
        );
        assert_eq!(
            decode_file_part(&json!({ "@type": "data", "data": encoded }), 3),
            Err(TelegramTransportError::MediaTooLarge)
        );
        assert_eq!(
            decode_file_part(&json!({ "@type": "data", "data": "" }), 10),
            Err(TelegramTransportError::MediaUnavailable)
        );
        assert_eq!(
            decode_file_part(&json!({ "@type": "file", "data": encoded }), 10),
            Err(TelegramTransportError::NativeProtocol)
        );
    }

    #[test]
    fn chat_photo_metadata_is_parsed_and_bounded() {
        let chat = |photo: Value| {
            json!({
                "@type": "chat", "id": 42, "title": "Friend",
                "type": { "@type": "chatTypePrivate" }, "unread_count": 0, "photo": photo,
            })
        };
        let parsed = parse_chat(&chat(json!({
            "small": { "@type": "file", "id": 77, "size": 5000,
                       "remote": { "unique_id": "AQADBAADr6cxG" } },
            "big": { "@type": "file", "id": 78 },
            "minithumbnail": { "width": 40, "height": 40, "data": SYNTHETIC_JPEG_BASE64 },
        })))
        .unwrap();
        let photo = parsed.photo.unwrap();
        assert_eq!(photo.small_file_id, 77);
        assert_eq!(photo.unique_id.as_deref(), Some("AQADBAADr6cxG"));
        assert!(photo.minithumbnail.is_some());

        let odd_id = parse_chat(&chat(json!({
            "small": { "@type": "file", "id": 77, "remote": { "unique_id": "../x" } },
        })))
        .unwrap();
        assert_eq!(odd_id.photo.unwrap().unique_id, None);

        assert_eq!(parse_chat(&chat(json!({ "small": { "id": 0 } }))).unwrap().photo, None);
        assert_eq!(parse_chat(&chat(Value::Null)).unwrap().photo, None);
    }
}
