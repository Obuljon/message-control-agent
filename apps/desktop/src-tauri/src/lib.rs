use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WindowEvent};
use tokio_util::sync::CancellationToken;
use wall_e_adapter_ai::{
    AiProviderConfig, AiProviderEngine, AiProviderError, AiProviderSettings, AiResponse,
    ProviderKind,
};
use wall_e_adapter_max::{MaxAdapter, ReqwestMaxTransport};
use wall_e_adapter_telegram::{TelegramAccountSettings, TelegramAuthState};
use wall_e_core::{
    AccountId, CredentialError, CredentialKey, CredentialStore, ProviderId, RuntimeStatus,
    SecretValue,
};
use wall_e_platform::OsCredentialStore;
use wall_e_runtime::{
    BackgroundRuntime, BackgroundStartError, MessengerAdapter, RuntimeService, RuntimeSettings,
};

mod mvp_state;
mod storage;
mod telegram_lifecycle;

use mvp_state::{
    MvpState, SyntheticAuthorizationStatus, SyntheticChat, SyntheticMessage,
    SyntheticTelegramAccount,
};
use storage::{ProtectedStorageRuntime, ProtectedStorageStatus};
use telegram_lifecycle::{TelegramAuthorizationHandle, TelegramLifecycle};

struct AppRuntime {
    service: RuntimeService,
    background: Option<BackgroundRuntime>,
    storage: Option<ProtectedStorageRuntime>,
    telegram: Option<TelegramLifecycle>,
    mvp: MvpState,
    ai: AiRuntime,
    settings_path: PathBuf,
    quitting: bool,
}

struct AiRuntime {
    engine: AiProviderEngine<OsCredentialStore>,
    settings: AiProviderSettings,
    active_request: Arc<Mutex<Option<CancellationToken>>>,
    provider_id: ProviderId,
}

impl AiRuntime {
    fn new() -> Self {
        Self {
            engine: AiProviderEngine::new(Arc::new(OsCredentialStore)),
            settings: AiProviderSettings::default(),
            active_request: Arc::new(Mutex::new(None)),
            provider_id: ProviderId::new("ai-primary")
                .expect("static AI provider identifier is valid"),
        }
    }

    fn config(&self, settings: &AiProviderSettings) -> Result<AiProviderConfig, String> {
        Ok(AiProviderConfig {
            provider_id: self.provider_id.clone(),
            provider: settings.provider,
            endpoint: settings.endpoint.clone(),
            model: settings.model.clone(),
            enabled: settings.enabled,
            timeout: std::time::Duration::from_secs(60),
        })
    }

    fn settings(&self) -> Result<AiProviderSettings, String> {
        let mut settings = self.settings.clone();
        settings.api_key_configured = self
            .engine
            .api_key_configured(&self.provider_id, settings.provider)
            .map_err(map_ai_error)?;
        Ok(settings)
    }

    fn save_settings(
        &mut self,
        mut settings: AiProviderSettings,
        api_key: String,
    ) -> Result<AiProviderSettings, String> {
        let config = self.config(&settings)?;
        config.validate().map_err(map_ai_error)?;
        if !api_key.is_empty() {
            let secret =
                SecretValue::new(api_key).map_err(|_| "AI API key is invalid".to_owned())?;
            self.engine
                .save_api_key(&self.provider_id, settings.provider, &secret)
                .map_err(map_ai_error)?;
        }
        settings.api_key_configured = self
            .engine
            .api_key_configured(&self.provider_id, settings.provider)
            .map_err(map_ai_error)?;
        self.settings = settings;
        Ok(self.settings.clone())
    }

    fn remove_key(&mut self) -> Result<AiProviderSettings, String> {
        self.engine
            .remove_api_key(&self.provider_id, self.settings.provider)
            .map_err(map_ai_error)?;
        self.settings.api_key_configured = false;
        Ok(self.settings.clone())
    }

    fn begin_request(&self) -> Result<CancellationToken, String> {
        let mut active =
            self.active_request.lock().map_err(|_| "AI request state is unavailable".to_owned())?;
        if active.is_some() {
            return Err("another AI request is already running".to_owned());
        }
        let token = CancellationToken::new();
        *active = Some(token.clone());
        Ok(token)
    }

    fn finish_request(&self) {
        if let Ok(mut active) = self.active_request.lock() {
            *active = None;
        }
    }

    fn cancel_request(&self) -> bool {
        self.active_request
            .lock()
            .ok()
            .and_then(|active| active.as_ref().cloned())
            .map(|token| {
                token.cancel();
                true
            })
            .unwrap_or(false)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedRuntimeState {
    #[serde(flatten)]
    settings: RuntimeSettings,
    #[serde(default)]
    automation_paused: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
enum MaxConnectionState {
    CredentialSaved,
    Connected,
    AuthRequired,
    PermissionDenied,
    Unavailable,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
struct MaxAccountStatus {
    configured: bool,
    state: MaxConnectionState,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
enum TelegramConnectionState {
    Disabled,
    WaitingForStorage,
    ReadyForAuthorization,
    Blocked,
    Stopped,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
enum TelegramAuthorizationState {
    Required,
    Disabled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
enum TelegramNativeState {
    LibraryUnavailable,
    LibraryAvailable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
enum TelegramClientState {
    NotChecked,
    Verified,
    VerificationFailed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
enum TelegramVaultState {
    Available,
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
enum TelegramStorageState {
    Starting,
    Available,
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
struct TelegramStatus {
    integration: &'static str,
    native_transport: TelegramNativeState,
    native_client: TelegramClientState,
    tdlib_version: Option<String>,
    credential_vault: TelegramVaultState,
    protected_storage: TelegramStorageState,
    security_ready: bool,
    state: TelegramConnectionState,
    authorization: TelegramAuthorizationState,
    authorization_enabled: bool,
    authenticated: bool,
    account: Option<&'static str>,
    capabilities: [&'static str; 4],
    message: String,
}

#[derive(Debug, Clone, Serialize)]
struct TelegramAuthorizationStatus {
    account_id: String,
    state: TelegramAuthState,
    message: String,
}

fn max_credential_key(account_id: &AccountId) -> Result<CredentialKey, String> {
    CredentialKey::new(format!("max:account:{account_id}"))
        .map_err(|_| "MAX account identifier is invalid".to_owned())
}

fn max_account_id(value: String) -> Result<AccountId, String> {
    AccountId::new(value).map_err(|_| "MAX account identifier is invalid".to_owned())
}

fn tdlib_library_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "tdjson.dll"
    }
    #[cfg(target_os = "macos")]
    {
        "libtdjson.dylib"
    }
    #[cfg(target_os = "linux")]
    {
        "libtdjson.so"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        "libtdjson.so"
    }
}

fn configured_tdlib_path(app: &AppHandle) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        if let Some(path) = std::env::var_os("WALLE_TDLIB_LIBRARY") {
            let path = PathBuf::from(path);
            if path.is_absolute() {
                return Some(path);
            }
        }

        let local_build = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.native/tdlib-build")
            .join(tdlib_library_name());
        if local_build.is_file() {
            return Some(local_build);
        }
    }
    app.path().resource_dir().ok().map(|path| path.join("tdlib").join(tdlib_library_name()))
}

fn telegram_session_root(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|path| path.join("telegram"))
}

#[tauri::command]
fn get_telegram_status(state: tauri::State<'_, Mutex<AppRuntime>>) -> TelegramStatus {
    let runtime = state.lock().expect("runtime state mutex is not poisoned");
    let snapshot =
        runtime.telegram.as_ref().map(TelegramLifecycle::snapshot).unwrap_or_else(|| {
            telegram_lifecycle::TelegramLifecycleSnapshot {
                native_transport: TelegramNativeState::LibraryUnavailable,
                native_client: TelegramClientState::NotChecked,
                tdlib_version: None,
                state: TelegramConnectionState::Stopped,
            }
        });
    let storage = runtime
        .storage
        .as_ref()
        .map(ProtectedStorageRuntime::status)
        .unwrap_or(ProtectedStorageStatus::Unavailable("storage_state_unavailable".to_owned()));
    let credential_vault = match &storage {
        ProtectedStorageStatus::Starting => TelegramVaultState::Unavailable,
        ProtectedStorageStatus::Ready => TelegramVaultState::Available,
        ProtectedStorageStatus::Unavailable(reason) if reason == "credential_vault_unavailable" => {
            TelegramVaultState::Unavailable
        }
        ProtectedStorageStatus::Unavailable(_) | ProtectedStorageStatus::Stopped => {
            TelegramVaultState::Available
        }
    };
    let protected_storage = match storage {
        ProtectedStorageStatus::Starting => TelegramStorageState::Starting,
        ProtectedStorageStatus::Ready => TelegramStorageState::Available,
        ProtectedStorageStatus::Unavailable(_) | ProtectedStorageStatus::Stopped => {
            TelegramStorageState::Unavailable
        }
    };
    let message = match snapshot.state {
        TelegramConnectionState::ReadyForAuthorization
            if matches!(protected_storage, TelegramStorageState::Available) =>
        {
            "Protected storage and native TDLib are ready for approved authorization testing; live authentication remains disabled."
        }
        TelegramConnectionState::WaitingForStorage | TelegramConnectionState::Disabled
            if matches!(protected_storage, TelegramStorageState::Starting) =>
        {
            "WALL-E is opening protected storage before preparing the Telegram authorization interface."
        }
        TelegramConnectionState::Blocked => {
            "Telegram preparation is blocked because protected storage or native TDLib verification is unavailable."
        }
        _ => {
            "Telegram authorization is disabled until explicit owner approval and platform-policy gates pass."
        }
    };
    let authorization = if matches!(snapshot.state, TelegramConnectionState::ReadyForAuthorization)
    {
        TelegramAuthorizationState::Required
    } else {
        TelegramAuthorizationState::Disabled
    };
    let security_ready = matches!(&protected_storage, TelegramStorageState::Available)
        && matches!(&credential_vault, TelegramVaultState::Available)
        && matches!(&snapshot.native_client, TelegramClientState::Verified);
    TelegramStatus {
        integration: "official_tdlib",
        native_transport: snapshot.native_transport,
        native_client: snapshot.native_client,
        tdlib_version: snapshot.tdlib_version,
        credential_vault,
        protected_storage,
        security_ready,
        state: snapshot.state,
        authorization,
        authorization_enabled: telegram_authorization_enabled(),
        authenticated: false,
        account: None,
        capabilities: [
            "user_authorization",
            "chat_discovery",
            "incoming_updates",
            "authorized_text",
        ],
        message: message.to_owned(),
    }
}

#[tauri::command]
fn get_protected_storage_status(
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> ProtectedStorageStatus {
    state
        .lock()
        .expect("runtime state mutex is not poisoned")
        .storage
        .as_ref()
        .map(ProtectedStorageRuntime::status)
        .unwrap_or(ProtectedStorageStatus::Stopped)
}

fn telegram_authorization_enabled() -> bool {
    telegram_authorization_enabled_for(
        cfg!(debug_assertions),
        std::env::var("WALLE_ENABLE_TELEGRAM_AUTHORIZATION").ok().as_deref(),
    )
}

fn telegram_authorization_enabled_for(debug_build: bool, gate_value: Option<&str>) -> bool {
    debug_build && gate_value == Some("1")
}

fn telegram_account_id(value: String) -> Result<AccountId, String> {
    AccountId::new(value).map_err(|_| "Telegram account identifier is invalid".to_owned())
}

fn telegram_credential_key(account_id: &AccountId, kind: &str) -> Result<CredentialKey, String> {
    CredentialKey::new(format!("telegram:account:{account_id}:{kind}"))
        .map_err(|_| "Telegram account identifier is invalid".to_owned())
}

fn telegram_authorization_handle(
    state: &tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<TelegramAuthorizationHandle, String> {
    state
        .lock()
        .map_err(|_| "runtime state is unavailable".to_owned())?
        .telegram
        .as_ref()
        .map(TelegramLifecycle::authorization)
        .ok_or_else(|| "Telegram runtime is unavailable".to_owned())
}

fn save_telegram_credential(
    store: &OsCredentialStore,
    key: &CredentialKey,
    value: &SecretValue,
) -> Result<(), String> {
    match store.create(key, value) {
        Ok(()) => Ok(()),
        Err(CredentialError::AlreadyExists) => {
            store.replace(key, value).map_err(map_telegram_credential_error)
        }
        Err(error) => Err(map_telegram_credential_error(error)),
    }
}

fn load_or_create_telegram_database_key(
    store: &OsCredentialStore,
    key: &CredentialKey,
) -> Result<SecretValue, String> {
    match store.retrieve(key) {
        Ok(value) => Ok(value),
        Err(CredentialError::NotFound) => {
            let mut bytes = [0_u8; 32];
            getrandom::fill(&mut bytes)
                .map_err(|_| "Telegram session key could not be generated".to_owned())?;
            let value = SecretValue::new(hex::encode(bytes))
                .map_err(|_| "Telegram session key could not be generated".to_owned())?;
            store.create(key, &value).map_err(map_telegram_credential_error)?;
            Ok(value)
        }
        Err(error) => Err(map_telegram_credential_error(error)),
    }
}

fn map_telegram_credential_error(error: CredentialError) -> String {
    match error {
        CredentialError::Unavailable => "the operating system credential vault is unavailable",
        CredentialError::InvalidKey | CredentialError::InvalidSecret => {
            "the Telegram credential is invalid"
        }
        CredentialError::NotFound => "the Telegram credential was not found",
        CredentialError::AlreadyExists | CredentialError::OperationFailed => {
            "the Telegram credential could not be stored"
        }
    }
    .to_owned()
}

fn map_telegram_transport_error(error: wall_e_adapter_telegram::TelegramTransportError) -> String {
    match error {
        wall_e_adapter_telegram::TelegramTransportError::AuthRequired
        | wall_e_adapter_telegram::TelegramTransportError::AuthorizationState(_) => {
            "Telegram authorization is not ready for this action"
        }
        wall_e_adapter_telegram::TelegramTransportError::Timeout
        | wall_e_adapter_telegram::TelegramTransportError::Network => {
            "Telegram authorization could not reach Telegram"
        }
        wall_e_adapter_telegram::TelegramTransportError::PermissionDenied => {
            "Telegram denied this authorization action"
        }
        wall_e_adapter_telegram::TelegramTransportError::NativeUnavailable
        | wall_e_adapter_telegram::TelegramTransportError::NativeClosed => {
            "native Telegram runtime is unavailable"
        }
        wall_e_adapter_telegram::TelegramTransportError::Unsupported => {
            "this Telegram authorization action is not supported"
        }
        wall_e_adapter_telegram::TelegramTransportError::FloodWait { .. } => {
            "Telegram temporarily rate-limited authorization"
        }
        wall_e_adapter_telegram::TelegramTransportError::InvalidResponse
        | wall_e_adapter_telegram::TelegramTransportError::NativeProtocol => {
            "Telegram returned an invalid authorization response"
        }
        wall_e_adapter_telegram::TelegramTransportError::Cancelled => {
            "Telegram authorization was cancelled"
        }
        wall_e_adapter_telegram::TelegramTransportError::UnknownDelivery => {
            "Telegram authorization outcome is unknown; do not retry automatically"
        }
    }
    .to_owned()
}

fn authorization_message(state: TelegramAuthState) -> &'static str {
    match state {
        TelegramAuthState::WaitTdlibParameters => "TDLib parameters are required.",
        TelegramAuthState::WaitEncryptionKey => "TDLib is waiting for its encrypted database key.",
        TelegramAuthState::WaitPhoneNumber => "Enter the phone number for this Telegram account.",
        TelegramAuthState::WaitCode => "Enter the Telegram authorization code.",
        TelegramAuthState::WaitPassword => "Enter the Telegram two-step verification password.",
        TelegramAuthState::WaitEmailAddress => {
            "Telegram requires an email address; this MVP does not collect it."
        }
        TelegramAuthState::WaitEmailCode => {
            "Telegram requires an email code; this MVP does not collect it."
        }
        TelegramAuthState::WaitOtherDeviceConfirmation => {
            "Confirm this login from another Telegram device."
        }
        TelegramAuthState::WaitRegistration => {
            "This account requires registration, which is disabled in this MVP."
        }
        TelegramAuthState::WaitPremiumPurchase => "Telegram requires a premium authorization step.",
        TelegramAuthState::Ready => "Telegram authorization is ready.",
        TelegramAuthState::LoggingOut => "Telegram is logging out.",
        TelegramAuthState::Closing => "Telegram is closing the local session.",
        TelegramAuthState::Closed => "Telegram authorization session is closed.",
        TelegramAuthState::Failed => "Telegram authorization failed safely.",
    }
}

fn authorization_status(
    account_id: &AccountId,
    state: TelegramAuthState,
) -> TelegramAuthorizationStatus {
    TelegramAuthorizationStatus {
        account_id: account_id.as_str().to_owned(),
        state,
        message: authorization_message(state).to_owned(),
    }
}

fn validate_phone_number(phone_number: &str) -> Result<&str, String> {
    let phone_number = phone_number.trim();
    if !(7..=32).contains(&phone_number.chars().count())
        || !phone_number.starts_with('+')
        || phone_number.chars().skip(1).any(|character| {
            !(character.is_ascii_digit() || matches!(character, ' ' | '-' | '(' | ')'))
        })
    {
        return Err("phone number must use international format".to_owned());
    }
    Ok(phone_number)
}

fn validate_auth_code(code: &str) -> Result<&str, String> {
    let code = code.trim();
    if !(3..=16).contains(&code.len()) || !code.chars().all(|character| character.is_ascii_digit())
    {
        return Err("authorization code is invalid".to_owned());
    }
    Ok(code)
}

fn validate_auth_password(password: String) -> Result<SecretValue, String> {
    if password.chars().count() > 512 {
        return Err("authorization password is too long".to_owned());
    }
    SecretValue::new(password).map_err(|_| "authorization password is invalid".to_owned())
}

#[tauri::command]
fn get_telegram_authorization_status(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
) -> Result<TelegramAuthorizationStatus, String> {
    let account_id = telegram_account_id(account_id)?;
    let handle = telegram_authorization_handle(&state)?;
    let current = handle.state(&account_id).unwrap_or(TelegramAuthState::Closed);
    Ok(authorization_status(&account_id, current))
}

#[tauri::command]
async fn start_telegram_authorization(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
    api_id: i32,
    api_hash: String,
) -> Result<TelegramAuthorizationStatus, String> {
    if !telegram_authorization_enabled() {
        return Err(
            "live Telegram authorization is disabled; obtain separate owner approval first"
                .to_owned(),
        );
    }
    let account_id = telegram_account_id(account_id)?;
    let settings = TelegramAccountSettings { api_id }
        .validate()
        .map_err(|_| "Telegram API ID is invalid".to_owned())?;
    let handle = telegram_authorization_handle(&state)?;
    if !handle.is_ready() {
        return Err("native Telegram runtime is not ready".to_owned());
    }
    let store = OsCredentialStore;
    let api_hash_key = telegram_credential_key(&account_id, "api_hash")?;
    let api_hash = if api_hash.trim().is_empty() {
        store.retrieve(&api_hash_key).map_err(map_telegram_credential_error)?
    } else {
        if api_hash.chars().count() > 256 {
            return Err("Telegram API hash is invalid".to_owned());
        }
        let value =
            SecretValue::new(api_hash).map_err(|_| "Telegram API hash is invalid".to_owned())?;
        save_telegram_credential(&store, &api_hash_key, &value)?;
        value
    };
    let database_key = telegram_credential_key(&account_id, "tdlib_key")?;
    let database_key = load_or_create_telegram_database_key(&store, &database_key)?;
    let next = handle
        .initialize(&account_id, settings, &api_hash, &database_key)
        .await
        .map_err(map_telegram_transport_error)?;
    Ok(authorization_status(&account_id, next))
}

#[tauri::command]
async fn submit_telegram_phone(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
    phone_number: String,
) -> Result<TelegramAuthorizationStatus, String> {
    if !telegram_authorization_enabled() {
        return Err(
            "live Telegram authorization is disabled; obtain separate owner approval first"
                .to_owned(),
        );
    }
    let account_id = telegram_account_id(account_id)?;
    let phone_number = validate_phone_number(&phone_number)?;
    let handle = telegram_authorization_handle(&state)?;
    let next = handle
        .set_phone_number(&account_id, phone_number)
        .await
        .map_err(map_telegram_transport_error)?;
    Ok(authorization_status(&account_id, next))
}

#[tauri::command]
async fn submit_telegram_code(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
    code: String,
) -> Result<TelegramAuthorizationStatus, String> {
    if !telegram_authorization_enabled() {
        return Err(
            "live Telegram authorization is disabled; obtain separate owner approval first"
                .to_owned(),
        );
    }
    let account_id = telegram_account_id(account_id)?;
    let code = validate_auth_code(&code)?;
    let handle = telegram_authorization_handle(&state)?;
    let next = handle.check_code(&account_id, code).await.map_err(map_telegram_transport_error)?;
    Ok(authorization_status(&account_id, next))
}

#[tauri::command]
async fn submit_telegram_password(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
    password: String,
) -> Result<TelegramAuthorizationStatus, String> {
    if !telegram_authorization_enabled() {
        return Err(
            "live Telegram authorization is disabled; obtain separate owner approval first"
                .to_owned(),
        );
    }
    let account_id = telegram_account_id(account_id)?;
    let password = validate_auth_password(password)?;
    let handle = telegram_authorization_handle(&state)?;
    let next = handle
        .check_password(&account_id, &password)
        .await
        .map_err(map_telegram_transport_error)?;
    Ok(authorization_status(&account_id, next))
}

#[tauri::command]
async fn cancel_telegram_authorization(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
) -> Result<TelegramAuthorizationStatus, String> {
    if !telegram_authorization_enabled() {
        return Err(
            "live Telegram authorization is disabled; obtain separate owner approval first"
                .to_owned(),
        );
    }
    let account_id = telegram_account_id(account_id)?;
    let handle = telegram_authorization_handle(&state)?;
    handle.cancel(&account_id).await.map_err(map_telegram_transport_error)?;
    Ok(authorization_status(&account_id, TelegramAuthState::Closed))
}

#[tauri::command]
async fn logout_telegram_account(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
) -> Result<TelegramAuthorizationStatus, String> {
    if !telegram_authorization_enabled() {
        return Err(
            "live Telegram authorization is disabled; obtain separate owner approval first"
                .to_owned(),
        );
    }
    let account_id = telegram_account_id(account_id)?;
    let handle = telegram_authorization_handle(&state)?;
    let next = handle.log_out(&account_id).await.map_err(map_telegram_transport_error)?;
    if next == TelegramAuthState::Closed {
        let key = telegram_credential_key(&account_id, "tdlib_key")?;
        OsCredentialStore.delete(&key).map_err(map_telegram_credential_error)?;
    }
    Ok(authorization_status(&account_id, next))
}

#[tauri::command]
fn get_synthetic_telegram_accounts(
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Vec<SyntheticTelegramAccount> {
    state.lock().expect("runtime state mutex is not poisoned").mvp.accounts()
}

#[tauri::command]
fn start_synthetic_telegram_authorization(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
) -> Result<SyntheticAuthorizationStatus, String> {
    state
        .lock()
        .map_err(|_| "runtime state is unavailable".to_owned())?
        .mvp
        .start_authorization(&account_id)
}

#[tauri::command]
fn submit_synthetic_telegram_phone(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
    phone: String,
) -> Result<SyntheticAuthorizationStatus, String> {
    state
        .lock()
        .map_err(|_| "runtime state is unavailable".to_owned())?
        .mvp
        .submit_phone(&account_id, &phone)
}

#[tauri::command]
fn submit_synthetic_telegram_code(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
    code: String,
) -> Result<SyntheticAuthorizationStatus, String> {
    state
        .lock()
        .map_err(|_| "runtime state is unavailable".to_owned())?
        .mvp
        .submit_code(&account_id, &code)
}

#[tauri::command]
fn disconnect_synthetic_telegram(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
) -> Result<SyntheticAuthorizationStatus, String> {
    state.lock().map_err(|_| "runtime state is unavailable".to_owned())?.mvp.disconnect(&account_id)
}

#[tauri::command]
fn get_synthetic_chats(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
) -> Result<Vec<SyntheticChat>, String> {
    state.lock().map_err(|_| "runtime state is unavailable".to_owned())?.mvp.chats(&account_id)
}

#[tauri::command]
fn get_synthetic_messages(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
    chat_id: String,
) -> Result<Vec<SyntheticMessage>, String> {
    state
        .lock()
        .map_err(|_| "runtime state is unavailable".to_owned())?
        .mvp
        .messages(&account_id, &chat_id)
}

#[tauri::command]
fn send_synthetic_message(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    account_id: String,
    chat_id: String,
    body: String,
) -> Result<SyntheticMessage, String> {
    state.lock().map_err(|_| "runtime state is unavailable".to_owned())?.mvp.send_message(
        &account_id,
        &chat_id,
        &body,
    )
}

#[tauri::command]
fn get_ai_provider_settings(
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<AiProviderSettings, String> {
    state.lock().map_err(|_| "runtime state is unavailable".to_owned())?.ai.settings()
}

#[tauri::command]
fn save_ai_provider_settings(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    settings: AiProviderSettings,
    api_key: String,
) -> Result<AiProviderSettings, String> {
    state
        .lock()
        .map_err(|_| "runtime state is unavailable".to_owned())?
        .ai
        .save_settings(settings, api_key)
}

#[tauri::command]
fn remove_ai_provider_key(
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<AiProviderSettings, String> {
    state.lock().map_err(|_| "runtime state is unavailable".to_owned())?.ai.remove_key()
}

#[derive(Debug, Clone, Serialize)]
struct AiConnectionStatus {
    provider: ProviderKind,
    model: String,
    connected: bool,
    message: String,
}

#[derive(Debug, Clone, Serialize)]
struct AiRequestStatus {
    cancelled: bool,
    message: String,
}

#[tauri::command]
async fn test_ai_provider_connection(
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<AiConnectionStatus, String> {
    let (engine, config, active) = {
        let runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
        let config = runtime.ai.config(&runtime.ai.settings)?;
        (runtime.ai.engine.clone(), config, runtime.ai.begin_request()?)
    };
    let result = engine.test_connection(&config, &active).await;
    let runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    runtime.ai.finish_request();
    result
        .map(|()| AiConnectionStatus {
            provider: config.provider,
            model: config.model,
            connected: true,
            message: "AI provider connection is ready.".to_owned(),
        })
        .map_err(map_ai_error)
}

#[tauri::command]
async fn complete_ai_prompt(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    prompt: String,
) -> Result<AiResponse, String> {
    let (engine, config, active) = {
        let runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
        let config = runtime.ai.config(&runtime.ai.settings)?;
        (runtime.ai.engine.clone(), config, runtime.ai.begin_request()?)
    };
    let result = engine.complete(&config, &prompt, &active).await;
    let runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    runtime.ai.finish_request();
    result.map_err(map_ai_error)
}

#[tauri::command]
fn cancel_ai_request(
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<AiRequestStatus, String> {
    let runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    let cancelled = runtime.ai.cancel_request();
    Ok(AiRequestStatus {
        cancelled,
        message: if cancelled {
            "AI request cancellation was requested.".to_owned()
        } else {
            "No AI request is running.".to_owned()
        },
    })
}

fn map_ai_error(error: AiProviderError) -> String {
    match error {
        AiProviderError::InvalidConfig(reason) => {
            format!("AI provider configuration is invalid: {reason}")
        }
        AiProviderError::Disabled => {
            "AI provider use is disabled; enable it explicitly first".to_owned()
        }
        AiProviderError::CredentialRequired => "an AI provider API key is required".to_owned(),
        AiProviderError::CredentialUnavailable => {
            "the operating system credential vault is unavailable".to_owned()
        }
        AiProviderError::Cancelled => "AI request was cancelled".to_owned(),
        AiProviderError::Timeout => "AI provider request timed out".to_owned(),
        AiProviderError::Network => "AI provider network request failed".to_owned(),
        AiProviderError::Unauthorized => "AI provider authorization failed".to_owned(),
        AiProviderError::RateLimited { .. } => {
            "AI provider temporarily rate-limited the request".to_owned()
        }
        AiProviderError::Unavailable => "AI provider is unavailable".to_owned(),
        AiProviderError::InvalidResponse => "AI provider returned an invalid response".to_owned(),
    }
}

fn map_credential_error(error: CredentialError) -> String {
    match error {
        CredentialError::Unavailable => {
            "the operating system credential vault is unavailable".to_owned()
        }
        CredentialError::AlreadyExists => "the MAX credential already exists".to_owned(),
        CredentialError::InvalidKey | CredentialError::InvalidSecret => {
            "the MAX credential is invalid".to_owned()
        }
        CredentialError::NotFound => "the MAX credential was not found".to_owned(),
        CredentialError::OperationFailed => "the MAX credential operation failed".to_owned(),
    }
}

impl AppRuntime {
    fn new(
        settings_path: PathBuf,
        storage_path: PathBuf,
        state: PersistedRuntimeState,
        runtime_handle: &tauri::async_runtime::TokioHandle,
        library_path: Option<PathBuf>,
        session_root: Option<PathBuf>,
    ) -> Result<Self, BackgroundStartError> {
        let mut service = RuntimeService::default();
        service.set_settings(state.settings);
        if state.automation_paused {
            let _ = service.pause();
        }
        let storage = ProtectedStorageRuntime::start(runtime_handle, storage_path, "primary");
        let telegram = TelegramLifecycle::start(
            runtime_handle,
            storage.status_handle(),
            library_path,
            session_root,
        );
        let mut runtime = Self {
            service,
            background: None,
            storage: Some(storage),
            telegram: Some(telegram),
            mvp: MvpState::default(),
            ai: AiRuntime::new(),
            settings_path,
            quitting: false,
        };
        runtime.start_background(runtime_handle)?;
        Ok(runtime)
    }

    fn start_background(
        &mut self,
        runtime_handle: &tauri::async_runtime::TokioHandle,
    ) -> Result<(), BackgroundStartError> {
        if self.background.is_some() {
            return Err(BackgroundStartError::AlreadyRunning);
        }
        self.background = Some(BackgroundRuntime::start_with_handle(runtime_handle)?);
        Ok(())
    }

    fn status(&self) -> RuntimeStatus {
        let mut status = self.service.status();
        status.background_active =
            self.background.as_ref().map(|background| background.health().active).unwrap_or(false);
        status
    }
    fn persist_state(&self) -> Result<(), String> {
        persist_state(
            &self.settings_path,
            &PersistedRuntimeState {
                settings: self.service.settings(),
                automation_paused: self.service.status().automation_paused,
            },
        )
    }
}

fn load_state(app: &AppHandle) -> PersistedRuntimeState {
    let path = settings_path(app);
    fs::read_to_string(path)
        .ok()
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .unwrap_or_default()
}

fn settings_path(app: &AppHandle) -> PathBuf {
    app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from(".")).join("runtime-settings.json")
}

fn storage_path(app: &AppHandle) -> PathBuf {
    app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from(".")).join("walle.db")
}

fn persist_state(path: &PathBuf, state: &PersistedRuntimeState) -> Result<(), String> {
    let parent = path.parent().ok_or_else(|| "settings path is unavailable".to_owned())?;
    fs::create_dir_all(parent).map_err(|_| "settings directory could not be created".to_owned())?;
    let temporary = path.with_extension("json.tmp");
    let contents = serde_json::to_vec_pretty(state)
        .map_err(|_| "settings could not be serialized".to_owned())?;
    fs::write(&temporary, contents).map_err(|_| "settings could not be written".to_owned())?;
    fs::rename(&temporary, path).map_err(|_| "settings could not be committed".to_owned())
}

fn validate_settings_update(
    current: &RuntimeSettings,
    requested: &RuntimeSettings,
) -> Result<(), String> {
    if current.autostart_enabled != requested.autostart_enabled {
        return Err("autostart must be changed through the autostart command".to_owned());
    }
    Ok(())
}

fn notify_state(app: &AppHandle, body: &'static str) {
    let state = app.state::<Mutex<AppRuntime>>();
    if state.lock().map(|runtime| runtime.service.settings().notifications_enabled).unwrap_or(false)
    {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder().title("WALL-E").body(body).show();
    }
}

fn graceful_exit(app: &AppHandle) {
    let (background, telegram, storage) = {
        let state = app.state::<Mutex<AppRuntime>>();
        let Ok(mut runtime) = state.lock() else { return };
        if runtime.quitting {
            return;
        }
        runtime.quitting = true;
        runtime.service.begin_shutdown();
        (runtime.background.take(), runtime.telegram.take(), runtime.storage.take())
    };
    tauri::async_runtime::block_on(async move {
        if let Some(mut telegram) = telegram {
            telegram.shutdown().await;
        }
        if let Some(mut background) = background {
            background.shutdown().await;
        }
        if let Some(mut storage) = storage {
            storage.shutdown().await;
        }
    });
    if let Ok(mut runtime) = app.state::<Mutex<AppRuntime>>().lock() {
        runtime.service.finish_shutdown();
    }
    app.exit(0);
}

#[tauri::command]
fn get_runtime_status(state: tauri::State<'_, Mutex<AppRuntime>>) -> RuntimeStatus {
    state.lock().expect("runtime state mutex is not poisoned").status()
}

#[tauri::command]
fn get_runtime_settings(state: tauri::State<'_, Mutex<AppRuntime>>) -> RuntimeSettings {
    state.lock().expect("runtime state mutex is not poisoned").service.settings()
}

#[tauri::command]
fn set_runtime_settings(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    settings: RuntimeSettings,
) -> Result<RuntimeSettings, String> {
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    let previous = runtime.service.settings();
    validate_settings_update(&previous, &settings)?;
    runtime.service.set_settings(settings);
    if let Err(error) = runtime.persist_state() {
        runtime.service.set_settings(previous);
        return Err(error);
    }
    Ok(runtime.service.settings())
}

#[tauri::command]
fn pause_automation(
    app: AppHandle,
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<RuntimeStatus, String> {
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    runtime
        .service
        .pause()
        .map_err(|_| "runtime cannot be paused in its current state".to_owned())?;
    runtime.persist_state()?;
    let status = runtime.status();
    drop(runtime);
    notify_state(&app, "Automation is paused.");
    Ok(status)
}

#[tauri::command]
fn resume_automation(
    app: AppHandle,
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<RuntimeStatus, String> {
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    runtime
        .service
        .resume()
        .map_err(|_| "runtime cannot be resumed; clear emergency stop or restart".to_owned())?;
    runtime.persist_state()?;
    let status = runtime.status();
    drop(runtime);
    notify_state(&app, "Automation is resumed.");
    Ok(status)
}

#[tauri::command]
fn emergency_stop(
    app: AppHandle,
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<RuntimeStatus, String> {
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    runtime.service.emergency_stop();
    let status = runtime.status();
    drop(runtime);
    notify_state(&app, "Emergency stop enabled.");
    Ok(status)
}

#[tauri::command]
fn reset_emergency_stop(
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<RuntimeStatus, String> {
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    runtime
        .service
        .reset_emergency_stop()
        .map_err(|_| "emergency stop is not active".to_owned())?;
    runtime.persist_state()?;
    Ok(runtime.status())
}

#[tauri::command]
fn set_autostart(
    app: AppHandle,
    state: tauri::State<'_, Mutex<AppRuntime>>,
    enabled: bool,
) -> Result<RuntimeSettings, String> {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|_| "autostart could not be enabled".to_owned())?;
    } else {
        manager.disable().map_err(|_| "autostart could not be disabled".to_owned())?;
    }
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    let previous = runtime.service.settings();
    let mut settings = previous.clone();
    settings.autostart_enabled = enabled;
    runtime.service.set_settings(settings);
    if let Err(error) = runtime.persist_state() {
        runtime.service.set_settings(previous.clone());
        let rollback =
            if previous.autostart_enabled { manager.enable() } else { manager.disable() };
        if rollback.is_err() {
            return Err("autostart and runtime settings could not be rolled back".to_owned());
        }
        return Err(error);
    }
    Ok(runtime.service.settings())
}

#[tauri::command]
fn quit_application(app: AppHandle) {
    graceful_exit(&app);
}

#[tauri::command]
fn save_max_credential(account_id: String, token: String) -> Result<MaxAccountStatus, String> {
    let account_id = max_account_id(account_id)?;
    let key = max_credential_key(&account_id)?;
    let value = SecretValue::new(token).map_err(|_| "MAX token is invalid".to_owned())?;
    let store = OsCredentialStore;
    match store.create(&key, &value) {
        Ok(()) => {
            Ok(MaxAccountStatus { configured: true, state: MaxConnectionState::CredentialSaved })
        }
        Err(CredentialError::AlreadyExists) => {
            store.replace(&key, &value).map_err(map_credential_error)?;
            Ok(MaxAccountStatus { configured: true, state: MaxConnectionState::CredentialSaved })
        }
        Err(error) => Err(map_credential_error(error)),
    }
}

#[tauri::command]
async fn test_max_connection(account_id: String) -> Result<MaxAccountStatus, String> {
    let account_id = max_account_id(account_id)?;
    let adapter = MaxAdapter::production(
        std::sync::Arc::new(OsCredentialStore),
        std::sync::Arc::new(ReqwestMaxTransport::default()),
    );
    match adapter.connect(&account_id).await {
        Ok(_) => Ok(MaxAccountStatus { configured: true, state: MaxConnectionState::Connected }),
        Err(wall_e_runtime::AdapterError::AuthRequired) => {
            Ok(MaxAccountStatus { configured: false, state: MaxConnectionState::AuthRequired })
        }
        Err(wall_e_runtime::AdapterError::PermissionDenied) => {
            Ok(MaxAccountStatus { configured: true, state: MaxConnectionState::PermissionDenied })
        }
        Err(wall_e_runtime::AdapterError::Failure) => {
            Ok(MaxAccountStatus { configured: true, state: MaxConnectionState::Unavailable })
        }
        Err(_) => Ok(MaxAccountStatus { configured: true, state: MaxConnectionState::Failed }),
    }
}

#[tauri::command]
fn delete_max_credential(account_id: String) -> Result<MaxAccountStatus, String> {
    let account_id = max_account_id(account_id)?;
    let key = max_credential_key(&account_id)?;
    OsCredentialStore.delete(&key).map_err(map_credential_error)?;
    Ok(MaxAccountStatus { configured: false, state: MaxConnectionState::AuthRequired })
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open WALL-E", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause automation", true, None::<&str>)?;
    let resume = MenuItem::with_id(app, "resume", "Resume automation", true, None::<&str>)?;
    let kill = MenuItem::with_id(app, "kill", "Emergency stop", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit WALL-E", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &pause, &resume, &kill, &quit])?;
    TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("WALL-E runtime")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            "pause" => {
                let state = app.state::<Mutex<AppRuntime>>();
                let _ = pause_automation(app.clone(), state);
            }
            "resume" => {
                let state = app.state::<Mutex<AppRuntime>>();
                let _ = resume_automation(app.clone(), state);
            }
            "kill" => {
                let state = app.state::<Mutex<AppRuntime>>();
                let _ = emergency_stop(app.clone(), state);
            }
            "quit" => graceful_exit(app),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();
    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }))
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                Some(vec!["--autostart"]),
            ))
            .plugin(tauri_plugin_notification::init())
            .plugin(tauri_plugin_window_state::Builder::default().build());
    }
    builder
        .setup(|app| {
            let settings_path = settings_path(app.handle());
            let storage_path = storage_path(app.handle());
            let state = load_state(app.handle());
            let runtime_handle = tauri::async_runtime::handle();
            let app_runtime = AppRuntime::new(
                settings_path,
                storage_path,
                state,
                runtime_handle.inner(),
                configured_tdlib_path(app.handle()),
                telegram_session_root(app.handle()),
            )
            .map_err(|error| Box::new(error) as Box<dyn std::error::Error>)?;
            app.manage(Mutex::new(app_runtime));
            if std::env::args().any(|argument| argument == "--autostart")
                && let Some(window) = app.get_webview_window("main")
            {
                let _ = window.hide();
            }
            build_tray(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let should_hide = window
                    .app_handle()
                    .state::<Mutex<AppRuntime>>()
                    .lock()
                    .map(|runtime| runtime.service.settings().close_to_tray && !runtime.quitting)
                    .unwrap_or(false);
                if should_hide {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_runtime_status,
            get_runtime_settings,
            set_runtime_settings,
            pause_automation,
            resume_automation,
            emergency_stop,
            reset_emergency_stop,
            set_autostart,
            quit_application,
            save_max_credential,
            test_max_connection,
            delete_max_credential,
            get_telegram_status,
            get_telegram_authorization_status,
            start_telegram_authorization,
            submit_telegram_phone,
            submit_telegram_code,
            submit_telegram_password,
            cancel_telegram_authorization,
            logout_telegram_account,
            get_protected_storage_status,
            get_synthetic_telegram_accounts,
            start_synthetic_telegram_authorization,
            submit_synthetic_telegram_phone,
            submit_synthetic_telegram_code,
            disconnect_synthetic_telegram,
            get_synthetic_chats,
            get_synthetic_messages,
            send_synthetic_message,
            get_ai_provider_settings,
            save_ai_provider_settings,
            remove_ai_provider_key,
            test_ai_provider_connection,
            complete_ai_prompt,
            cancel_ai_request
        ])
        .build(tauri::generate_context!())
        .expect("error while building WALL-E")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                let already_quitting = app
                    .state::<Mutex<AppRuntime>>()
                    .lock()
                    .map(|runtime| runtime.quitting)
                    .unwrap_or(true);
                if !already_quitting {
                    api.prevent_exit();
                    graceful_exit(app);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_state_is_backward_compatible_with_settings_only_files() {
        let state: PersistedRuntimeState = serde_json::from_str(
            r#"{"autostart_enabled":true,"close_to_tray":false,"notifications_enabled":false}"#,
        )
        .unwrap();

        assert!(state.settings.autostart_enabled);
        assert!(!state.settings.close_to_tray);
        assert!(!state.automation_paused);
    }

    #[test]
    fn generic_settings_update_cannot_desynchronize_autostart() {
        let current = RuntimeSettings::default();
        let requested = RuntimeSettings { autostart_enabled: true, ..current.clone() };

        assert!(validate_settings_update(&current, &requested).is_err());
    }

    #[test]
    fn authorization_input_validation_rejects_ambiguous_values() {
        assert_eq!(validate_phone_number("+15550001111").unwrap(), "+15550001111");
        assert!(validate_phone_number("15550001111").is_err());
        assert!(validate_phone_number("+1<script>").is_err());
        assert_eq!(validate_auth_code("12345").unwrap(), "12345");
        assert!(validate_auth_code("12a45").is_err());
        assert!(validate_auth_password("password\n".to_owned()).is_err());
    }

    #[test]
    fn authorization_status_never_contains_secret_input() {
        let account = AccountId::new("telegram-primary").unwrap();
        let status = authorization_status(&account, TelegramAuthState::WaitPassword);
        let serialized = serde_json::to_string(&status).unwrap();
        assert!(!serialized.contains("synthetic-password"));
        assert!(!serialized.contains("synthetic-api-hash"));
    }

    #[test]
    fn telegram_authorization_gate_is_default_deny() {
        assert!(!telegram_authorization_enabled_for(false, Some("1")));
        assert!(!telegram_authorization_enabled_for(true, None));
        assert!(!telegram_authorization_enabled_for(true, Some("0")));
        assert!(telegram_authorization_enabled_for(true, Some("1")));
    }

    #[test]
    fn app_runtime_owns_one_background_supervisor_slot() {
        let executor = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let handle = executor.handle().clone();
        let mut runtime = AppRuntime::new(
            PathBuf::from("/tmp/walle-runtime-startup-test.json"),
            PathBuf::from("/tmp/walle-runtime-startup-test.db"),
            PersistedRuntimeState::default(),
            &handle,
            None,
            None,
        )
        .unwrap();

        assert!(runtime.background.is_some());
        assert!(matches!(
            runtime.start_background(&handle),
            Err(BackgroundStartError::AlreadyRunning)
        ));
    }
}
