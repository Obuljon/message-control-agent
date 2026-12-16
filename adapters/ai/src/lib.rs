//! Messenger-independent AI provider contracts and implementations.
//!
//! This crate deliberately has no Telegram or other messenger dependency. The
//! desktop composition layer decides when a user-authorized request may run;
//! this crate validates provider configuration, retrieves no secrets itself,
//! and never logs prompts, keys or provider responses.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, RequestBuilder, Response, StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;
use tokio_util::sync::CancellationToken;
use wall_e_core::{CredentialError, CredentialKey, CredentialStore, ProviderId, SecretValue};

mod catalog;
pub use catalog::{PROVIDER_PRESETS, PricingTier, ProviderPreset, provider_preset};

const DEFAULT_OLLAMA_ENDPOINT: &str = "http://127.0.0.1:11434";
const MAX_PROMPT_CHARS: usize = 64_000;
const MAX_RESPONSE_BYTES: usize = 1_048_576;
const MAX_RESPONSE_CHARS: usize = 64_000;
const MAX_MODEL_CHARS: usize = 128;
const MAX_ENDPOINT_CHARS: usize = 2_048;
const MAX_MESSAGES: usize = 200;
const MAX_LISTED_MODELS: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Mock,
    OpenAiCompatible,
    Ollama,
}

impl ProviderKind {
    pub fn credential_name(self) -> &'static str {
        match self {
            Self::Mock => "mock",
            Self::OpenAiCompatible => "open_ai_compatible",
            Self::Ollama => "ollama",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiProviderSettings {
    pub provider: ProviderKind,
    pub endpoint: String,
    pub model: String,
    pub enabled: bool,
    pub api_key_configured: bool,
}

impl Default for AiProviderSettings {
    fn default() -> Self {
        Self {
            provider: ProviderKind::Mock,
            endpoint: String::new(),
            model: "synthetic-demo".to_owned(),
            enabled: false,
            api_key_configured: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiProviderConfig {
    /// Scopes the API key in the credential vault. Each saved connection has
    /// its own identifier, so one provider can hold several keys.
    pub provider_id: ProviderId,
    pub provider: ProviderKind,
    pub endpoint: String,
    pub model: String,
    pub enabled: bool,
    pub timeout: Duration,
    /// Absolute model-list URL when it differs from `{endpoint}/models`.
    pub models_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiRole {
    System,
    User,
    Assistant,
}

/// One chat message sent to a provider. Content is untrusted when it comes
/// from a messenger; the provider output is only ever shown as a draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiMessage {
    pub role: AiRole,
    pub content: String,
}

impl AiMessage {
    pub fn new(role: AiRole, content: impl Into<String>) -> Self {
        Self { role, content: content.into() }
    }
}

impl AiProviderConfig {
    pub fn validate(&self) -> Result<(), AiProviderError> {
        if self.model.is_empty()
            || self.model.chars().count() > MAX_MODEL_CHARS
            || self.model.chars().any(char::is_control)
        {
            return Err(AiProviderError::InvalidConfig("model is invalid"));
        }
        // A display name such as "Gemini 2.5 Flash" is not a model ID; Gemini
        // answers it with "unexpected model name format".
        if self.model.chars().any(char::is_whitespace) {
            return Err(AiProviderError::InvalidConfig(
                "model ID must not contain spaces; use an ID such as gemini-3.5-flash-lite, not the display name",
            ));
        }
        if !(Duration::from_secs(1)..=Duration::from_secs(120)).contains(&self.timeout) {
            return Err(AiProviderError::InvalidConfig("timeout is outside 1..120 seconds"));
        }
        if self.endpoint.chars().count() > MAX_ENDPOINT_CHARS
            || self.endpoint.chars().any(char::is_control)
        {
            return Err(AiProviderError::InvalidConfig("endpoint is invalid"));
        }
        if let Some(models_url) = &self.models_url {
            validated_base_url(self.provider, models_url)?;
        }
        match self.provider {
            ProviderKind::Mock => Ok(()),
            ProviderKind::OpenAiCompatible => {
                validated_base_url(self.provider, &self.endpoint)?;
                Ok(())
            }
            ProviderKind::Ollama => {
                let endpoint = if self.endpoint.trim().is_empty() {
                    DEFAULT_OLLAMA_ENDPOINT
                } else {
                    &self.endpoint
                };
                validated_base_url(self.provider, endpoint)?;
                Ok(())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AiResponse {
    pub provider: ProviderKind,
    pub model: String,
    pub text: String,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AiProviderError {
    #[error("AI provider configuration is invalid: {0}")]
    InvalidConfig(&'static str),
    #[error("AI provider use is disabled")]
    Disabled,
    #[error("AI provider credential is required")]
    CredentialRequired,
    #[error("AI credential vault is unavailable")]
    CredentialUnavailable,
    #[error("AI provider request was cancelled")]
    Cancelled,
    #[error("AI provider request timed out")]
    Timeout,
    #[error("AI provider network request failed")]
    Network,
    #[error("AI provider authorization failed")]
    Unauthorized,
    #[error("AI provider request was rate limited")]
    RateLimited { retry_after_seconds: Option<u64> },
    #[error("AI provider is unavailable")]
    Unavailable,
    #[error("AI provider response was invalid")]
    InvalidResponse,
    /// The provider answered but refused the request. `reason` is the
    /// provider's own message, sanitized and length-capped (untrusted text).
    #[error("AI provider rejected the request (HTTP {status}): {reason}")]
    Rejected { status: u16, reason: String },
}

#[async_trait]
pub trait AiProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;

    async fn test_connection(
        &self,
        config: &AiProviderConfig,
        api_key: Option<&SecretValue>,
        cancellation: &CancellationToken,
    ) -> Result<(), AiProviderError>;

    async fn complete(
        &self,
        config: &AiProviderConfig,
        api_key: Option<&SecretValue>,
        messages: &[AiMessage],
        cancellation: &CancellationToken,
    ) -> Result<AiResponse, AiProviderError>;

    async fn list_models(
        &self,
        config: &AiProviderConfig,
        api_key: Option<&SecretValue>,
        cancellation: &CancellationToken,
    ) -> Result<Vec<String>, AiProviderError>;
}

#[derive(Clone)]
struct HttpProvider {
    kind: ProviderKind,
    client: Client,
}

impl HttpProvider {
    fn new(kind: ProviderKind) -> Self {
        Self { kind, client: Client::new() }
    }

    fn url(&self, config: &AiProviderConfig, path: &str) -> Result<Url, AiProviderError> {
        let endpoint = if self.kind == ProviderKind::Ollama && config.endpoint.trim().is_empty() {
            DEFAULT_OLLAMA_ENDPOINT
        } else {
            config.endpoint.trim()
        };
        let base = validated_base_url(self.kind, endpoint)?;
        Url::parse(&format!("{}{}", base.as_str().trim_end_matches('/'), path))
            .map_err(|_| AiProviderError::InvalidConfig("endpoint is invalid"))
    }

    fn authenticated(
        &self,
        request: RequestBuilder,
        api_key: Option<&SecretValue>,
    ) -> RequestBuilder {
        match api_key {
            Some(key) => request.bearer_auth(key.expose()),
            None => request,
        }
    }

    async fn send(
        &self,
        request: RequestBuilder,
        config: &AiProviderConfig,
        cancellation: &CancellationToken,
    ) -> Result<Response, AiProviderError> {
        if cancellation.is_cancelled() {
            return Err(AiProviderError::Cancelled);
        }
        let request = request.timeout(config.timeout);
        tokio::select! {
            _ = cancellation.cancelled() => Err(AiProviderError::Cancelled),
            result = request.send() => result.map_err(map_reqwest_error),
        }
    }

    fn models_list_url(&self, config: &AiProviderConfig) -> Result<Url, AiProviderError> {
        match (&config.models_url, self.kind) {
            (Some(url), _) => validated_base_url(self.kind, url),
            (None, ProviderKind::Ollama) => self.url(config, "/api/tags"),
            (None, _) => self.url(config, "/models"),
        }
    }

    async fn json_response(response: Response) -> Result<Value, AiProviderError> {
        let status = response.status().as_u16();
        let bytes = response.bytes().await.map_err(map_reqwest_error)?;
        if bytes.len() > MAX_RESPONSE_BYTES {
            return Err(AiProviderError::InvalidResponse);
        }
        serde_json::from_slice(&bytes).map_err(|_| non_json_error(status, &bytes))
    }
}

#[async_trait]
impl AiProvider for HttpProvider {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    async fn test_connection(
        &self,
        config: &AiProviderConfig,
        api_key: Option<&SecretValue>,
        cancellation: &CancellationToken,
    ) -> Result<(), AiProviderError> {
        config.validate()?;
        if self.kind == ProviderKind::Mock {
            return Ok(());
        }
        // The model list is the cheapest authenticated call; providers with a
        // separate catalog (GitHub Models) do not serve `{endpoint}/models`.
        let url = self.models_list_url(config)?;
        let request = self.authenticated(self.client.get(url), api_key);
        let response = self.send(request, config, cancellation).await?;
        let response = ensure_success(response).await?;
        let _ = Self::json_response(response).await?;
        Ok(())
    }

    async fn complete(
        &self,
        config: &AiProviderConfig,
        api_key: Option<&SecretValue>,
        messages: &[AiMessage],
        cancellation: &CancellationToken,
    ) -> Result<AiResponse, AiProviderError> {
        config.validate()?;
        validate_messages(messages)?;
        let request = match self.kind {
            ProviderKind::OpenAiCompatible => {
                let body = json!({
                    "model": config.model,
                    "messages": messages,
                    "stream": false,
                });
                self.authenticated(
                    self.client.post(self.url(config, "/chat/completions")?),
                    api_key,
                )
                .json(&body)
            }
            ProviderKind::Ollama => {
                let body = json!({
                    "model": config.model,
                    "messages": messages,
                    "stream": false,
                });
                self.authenticated(self.client.post(self.url(config, "/api/chat")?), api_key)
                    .json(&body)
            }
            ProviderKind::Mock => return Err(AiProviderError::InvalidConfig("wrong provider")),
        };
        let response = self.send(request, config, cancellation).await?;
        let response = ensure_success(response).await?;
        let body = Self::json_response(response).await?;
        let text = match self.kind {
            ProviderKind::OpenAiCompatible => {
                body.pointer("/choices/0/message/content").and_then(Value::as_str)
            }
            ProviderKind::Ollama => body.pointer("/message/content").and_then(Value::as_str),
            ProviderKind::Mock => None,
        }
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| empty_completion_error(&body))?
        .to_owned();
        if text.chars().count() > MAX_RESPONSE_CHARS {
            return Err(AiProviderError::InvalidResponse);
        }
        Ok(AiResponse { provider: self.kind, model: config.model.clone(), text })
    }

    async fn list_models(
        &self,
        config: &AiProviderConfig,
        api_key: Option<&SecretValue>,
        cancellation: &CancellationToken,
    ) -> Result<Vec<String>, AiProviderError> {
        config.validate()?;
        if self.kind == ProviderKind::Mock {
            return Ok(vec!["synthetic-demo".to_owned()]);
        }
        let url = self.models_list_url(config)?;
        let request = self.authenticated(self.client.get(url), api_key);
        let response = self.send(request, config, cancellation).await?;
        let response = ensure_success(response).await?;
        let body = Self::json_response(response).await?;
        Ok(parse_model_list(&body))
    }
}

/// Reads model IDs from the shapes providers return: OpenAI `{data:[{id}]}`,
/// a bare array (GitHub Models catalog) or Ollama `{models:[{name}]}`.
/// Entries that are not short printable strings are skipped.
pub fn parse_model_list(body: &Value) -> Vec<String> {
    let entries = body
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| body.get("models").and_then(Value::as_array))
        .or_else(|| body.as_array());
    let mut models: Vec<String> = entries
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            entry
                .get("id")
                .or_else(|| entry.get("name"))
                .or_else(|| entry.get("model"))
                .and_then(Value::as_str)
        })
        .map(|id| id.trim().trim_start_matches("models/").to_owned())
        .filter(|id| {
            !id.is_empty()
                && id.chars().count() <= MAX_MODEL_CHARS
                && !id.chars().any(char::is_control)
        })
        .take(MAX_LISTED_MODELS)
        .collect();
    models.sort();
    models.dedup();
    models
}

struct MockProvider;

#[async_trait]
impl AiProvider for MockProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Mock
    }

    async fn test_connection(
        &self,
        config: &AiProviderConfig,
        _api_key: Option<&SecretValue>,
        cancellation: &CancellationToken,
    ) -> Result<(), AiProviderError> {
        config.validate()?;
        if cancellation.is_cancelled() {
            return Err(AiProviderError::Cancelled);
        }
        Ok(())
    }

    async fn complete(
        &self,
        config: &AiProviderConfig,
        _api_key: Option<&SecretValue>,
        messages: &[AiMessage],
        cancellation: &CancellationToken,
    ) -> Result<AiResponse, AiProviderError> {
        config.validate()?;
        validate_messages(messages)?;
        if cancellation.is_cancelled() {
            return Err(AiProviderError::Cancelled);
        }
        let last = messages.last().map(|message| message.content.as_str()).unwrap_or_default();
        Ok(AiResponse {
            provider: ProviderKind::Mock,
            model: config.model.clone(),
            text: format!("Synthetic mock response: {last}"),
        })
    }

    async fn list_models(
        &self,
        _config: &AiProviderConfig,
        _api_key: Option<&SecretValue>,
        _cancellation: &CancellationToken,
    ) -> Result<Vec<String>, AiProviderError> {
        Ok(vec!["synthetic-demo".to_owned()])
    }
}

/// Result of a request that may have tried several connections in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FallbackResponse {
    pub response: AiResponse,
    /// Index into the configs slice of the connection that answered.
    pub index: usize,
    /// Connections skipped before it, with the reason each failed.
    pub skipped: Vec<(usize, AiProviderError)>,
}

/// Whether a failure on one connection should move on to the next one.
/// Cancellation and invalid input stop immediately.
pub fn should_fall_back(error: &AiProviderError) -> bool {
    matches!(
        error,
        AiProviderError::RateLimited { .. }
            | AiProviderError::Unavailable
            | AiProviderError::Timeout
            | AiProviderError::Network
            | AiProviderError::Unauthorized
            | AiProviderError::CredentialRequired
            | AiProviderError::InvalidResponse
            | AiProviderError::Rejected { .. }
            | AiProviderError::Disabled
    )
}

pub struct AiProviderEngine<S> {
    credentials: Arc<S>,
    providers: BTreeMap<ProviderKind, Arc<dyn AiProvider>>,
}

impl<S> Clone for AiProviderEngine<S> {
    fn clone(&self) -> Self {
        Self { credentials: self.credentials.clone(), providers: self.providers.clone() }
    }
}

impl<S> AiProviderEngine<S>
where
    S: CredentialStore + 'static,
{
    pub fn new(credentials: Arc<S>) -> Self {
        let mut providers: BTreeMap<ProviderKind, Arc<dyn AiProvider>> = BTreeMap::new();
        providers.insert(ProviderKind::Mock, Arc::new(MockProvider));
        providers.insert(
            ProviderKind::OpenAiCompatible,
            Arc::new(HttpProvider::new(ProviderKind::OpenAiCompatible)),
        );
        providers.insert(ProviderKind::Ollama, Arc::new(HttpProvider::new(ProviderKind::Ollama)));
        Self { credentials, providers }
    }

    #[cfg(test)]
    fn with_provider(mut self, provider: Arc<dyn AiProvider>) -> Self {
        self.providers.insert(provider.kind(), provider);
        self
    }

    pub fn credential_key(
        provider_id: &ProviderId,
        kind: ProviderKind,
    ) -> Result<CredentialKey, AiProviderError> {
        CredentialKey::new(format!("ai:provider:{provider_id}:{}:api_key", kind.credential_name()))
            .map_err(|_| AiProviderError::InvalidConfig("provider identifier is invalid"))
    }

    pub fn api_key_configured(
        &self,
        provider_id: &ProviderId,
        kind: ProviderKind,
    ) -> Result<bool, AiProviderError> {
        if kind == ProviderKind::Mock {
            return Ok(false);
        }
        let key = Self::credential_key(provider_id, kind)?;
        match self.credentials.retrieve(&key) {
            Ok(_) => Ok(true),
            Err(CredentialError::NotFound) => Ok(false),
            Err(CredentialError::Unavailable) => Err(AiProviderError::CredentialUnavailable),
            Err(_) => Err(AiProviderError::InvalidResponse),
        }
    }

    pub fn save_api_key(
        &self,
        provider_id: &ProviderId,
        kind: ProviderKind,
        value: &SecretValue,
    ) -> Result<(), AiProviderError> {
        if kind == ProviderKind::Mock {
            return Err(AiProviderError::InvalidConfig("mock provider does not use an API key"));
        }
        let key = Self::credential_key(provider_id, kind)?;
        match self.credentials.create(&key, value) {
            Ok(()) => Ok(()),
            Err(CredentialError::AlreadyExists) => {
                self.credentials.replace(&key, value).map_err(map_credential_error)
            }
            Err(error) => Err(map_credential_error(error)),
        }
    }

    pub fn remove_api_key(
        &self,
        provider_id: &ProviderId,
        kind: ProviderKind,
    ) -> Result<(), AiProviderError> {
        if kind == ProviderKind::Mock {
            return Ok(());
        }
        let key = Self::credential_key(provider_id, kind)?;
        self.credentials.delete(&key).map_err(map_credential_error)
    }

    pub async fn test_connection(
        &self,
        config: &AiProviderConfig,
        cancellation: &CancellationToken,
    ) -> Result<(), AiProviderError> {
        config.validate()?;
        if !config.enabled {
            return Err(AiProviderError::Disabled);
        }
        if cancellation.is_cancelled() {
            return Err(AiProviderError::Cancelled);
        }
        let provider = self
            .providers
            .get(&config.provider)
            .cloned()
            .ok_or(AiProviderError::InvalidConfig("provider is unsupported"))?;
        let credential = self.load_credential(config)?;
        provider.test_connection(config, credential.as_ref(), cancellation).await
    }

    pub async fn complete(
        &self,
        config: &AiProviderConfig,
        prompt: &str,
        cancellation: &CancellationToken,
    ) -> Result<AiResponse, AiProviderError> {
        validate_prompt(prompt)?;
        self.complete_chat(config, &[AiMessage::new(AiRole::User, prompt)], cancellation).await
    }

    /// Lists model IDs. `api_key` overrides the stored key, which lets the UI
    /// load models before a new connection is saved.
    pub async fn list_models(
        &self,
        config: &AiProviderConfig,
        api_key: Option<&SecretValue>,
        cancellation: &CancellationToken,
    ) -> Result<Vec<String>, AiProviderError> {
        config.validate()?;
        let provider = self
            .providers
            .get(&config.provider)
            .cloned()
            .ok_or(AiProviderError::InvalidConfig("provider is unsupported"))?;
        let stored;
        let key = match api_key {
            Some(key) => Some(key),
            None => {
                stored = self.load_credential(config)?;
                stored.as_ref()
            }
        };
        provider.list_models(config, key, cancellation).await
    }

    /// Tries each enabled connection in order and returns the first answer.
    /// Rate limits, outages and key errors move on to the next connection.
    pub async fn complete_with_fallback(
        &self,
        configs: &[AiProviderConfig],
        messages: &[AiMessage],
        cancellation: &CancellationToken,
    ) -> Result<FallbackResponse, AiProviderError> {
        let mut skipped = Vec::new();
        let mut last_error = AiProviderError::Disabled;
        for (index, config) in configs.iter().enumerate() {
            if !config.enabled {
                continue;
            }
            match self.complete_chat(config, messages, cancellation).await {
                Ok(response) => return Ok(FallbackResponse { response, index, skipped }),
                Err(error) if should_fall_back(&error) => {
                    last_error = error.clone();
                    skipped.push((index, error));
                }
                Err(error) => return Err(error),
            }
        }
        Err(last_error)
    }

    pub async fn complete_chat(
        &self,
        config: &AiProviderConfig,
        messages: &[AiMessage],
        cancellation: &CancellationToken,
    ) -> Result<AiResponse, AiProviderError> {
        config.validate()?;
        validate_messages(messages)?;
        if !config.enabled {
            return Err(AiProviderError::Disabled);
        }
        if cancellation.is_cancelled() {
            return Err(AiProviderError::Cancelled);
        }
        let provider = self
            .providers
            .get(&config.provider)
            .cloned()
            .ok_or(AiProviderError::InvalidConfig("provider is unsupported"))?;
        let credential = self.load_credential(config)?;
        provider.complete(config, credential.as_ref(), messages, cancellation).await
    }

    fn load_credential(
        &self,
        config: &AiProviderConfig,
    ) -> Result<Option<SecretValue>, AiProviderError> {
        if config.provider == ProviderKind::Mock {
            return Ok(None);
        }
        let key = Self::credential_key(&config.provider_id, config.provider)?;
        match self.credentials.retrieve(&key) {
            Ok(value) => Ok(Some(value)),
            Err(CredentialError::NotFound) if config.provider == ProviderKind::Ollama => Ok(None),
            Err(CredentialError::NotFound) => Err(AiProviderError::CredentialRequired),
            Err(CredentialError::Unavailable) => Err(AiProviderError::CredentialUnavailable),
            Err(_) => Err(AiProviderError::InvalidResponse),
        }
    }
}

fn validate_messages(messages: &[AiMessage]) -> Result<(), AiProviderError> {
    if messages.is_empty() || messages.len() > MAX_MESSAGES {
        return Err(AiProviderError::InvalidConfig("messages are invalid"));
    }
    let total: usize = messages.iter().map(|message| message.content.chars().count()).sum();
    if total > MAX_PROMPT_CHARS
        || messages.iter().any(|message| message.content.contains('\0'))
        || messages.iter().all(|message| message.content.trim().is_empty())
    {
        return Err(AiProviderError::InvalidConfig("prompt is invalid"));
    }
    Ok(())
}

fn validate_prompt(prompt: &str) -> Result<(), AiProviderError> {
    if prompt.trim().is_empty()
        || prompt.chars().count() > MAX_PROMPT_CHARS
        || prompt.contains('\0')
    {
        return Err(AiProviderError::InvalidConfig("prompt is invalid"));
    }
    Ok(())
}

fn validated_base_url(kind: ProviderKind, endpoint: &str) -> Result<Url, AiProviderError> {
    if endpoint.is_empty() {
        return Err(AiProviderError::InvalidConfig("endpoint is required"));
    }
    let url =
        Url::parse(endpoint).map_err(|_| AiProviderError::InvalidConfig("endpoint is invalid"))?;
    if url.host_str().is_none()
        || url.username() != ""
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AiProviderError::InvalidConfig("endpoint is invalid"));
    }
    let secure = url.scheme() == "https";
    let local = url.host_str().is_some_and(is_loopback_host);
    if !secure && !(url.scheme() == "http" && local) {
        return Err(AiProviderError::InvalidConfig(match kind {
            ProviderKind::Ollama => "Ollama endpoint must use HTTPS or loopback HTTP",
            ProviderKind::OpenAiCompatible => "provider endpoint must use HTTPS or loopback HTTP",
            ProviderKind::Mock => "mock endpoint is invalid",
        }));
    }
    Ok(url)
}

fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Turn a non-success response into a specific error. The body is read
/// (bounded) so the provider's reason can be shown instead of a generic
/// "invalid response"; e.g. Gemini rejects a bad API key with HTTP 400.
async fn ensure_success(response: Response) -> Result<Response, AiProviderError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let retry_after_seconds = response
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok());
    let body = match response.bytes().await {
        Ok(bytes) if bytes.len() <= MAX_ERROR_BODY_BYTES => {
            serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null)
        }
        _ => Value::Null,
    };
    Err(classify_failure(status, retry_after_seconds, &body))
}

const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;
const MAX_REASON_CHARS: usize = 320;

fn classify_failure(
    status: StatusCode,
    retry_after_seconds: Option<u64>,
    body: &Value,
) -> AiProviderError {
    let reason = provider_error_message(body);
    let mentions_key = reason.as_deref().is_some_and(|reason| {
        let reason = reason.to_ascii_lowercase();
        reason.contains("api key") || reason.contains("authorization header")
    });
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => AiProviderError::Unauthorized,
        StatusCode::BAD_REQUEST if mentions_key => AiProviderError::Unauthorized,
        // OpenAI answers 429 `insufficient_quota` when the account has no
        // credit: waiting will not help, so show the provider's reason.
        StatusCode::TOO_MANY_REQUESTS if is_quota_exhausted(body) => AiProviderError::Rejected {
            status: status.as_u16(),
            reason: reason.unwrap_or_else(|| {
                "the account has no remaining quota or credit; check billing".to_owned()
            }),
        },
        StatusCode::TOO_MANY_REQUESTS => AiProviderError::RateLimited { retry_after_seconds },
        StatusCode::REQUEST_TIMEOUT
        | StatusCode::BAD_GATEWAY
        | StatusCode::SERVICE_UNAVAILABLE
        | StatusCode::GATEWAY_TIMEOUT => AiProviderError::Unavailable,
        status => AiProviderError::Rejected {
            status: status.as_u16(),
            reason: reason.unwrap_or_else(|| {
                status.canonical_reason().unwrap_or("request rejected").to_owned()
            }),
        },
    }
}

/// A success status whose body is not JSON (for example a plain `OK` from a
/// wrong path): say so, with a short sanitized excerpt, instead of a bare
/// "invalid response".
fn non_json_error(status: u16, body: &[u8]) -> AiProviderError {
    let excerpt: String = String::from_utf8_lossy(body).chars().take(80).collect();
    let excerpt = sanitize_reason(&excerpt);
    if excerpt.is_empty() {
        return AiProviderError::InvalidResponse;
    }
    AiProviderError::Rejected {
        status,
        reason: format!(
            "expected a JSON reply but got \"{excerpt}\"; check the endpoint URL and the API key"
        ),
    }
}

/// Whether a 429 body reports an exhausted account quota (OpenAI
/// `insufficient_quota`) rather than a temporary rate limit.
fn is_quota_exhausted(body: &Value) -> bool {
    let body = body.as_array().and_then(|items| items.first()).unwrap_or(body);
    ["/error/code", "/error/type"]
        .iter()
        .filter_map(|pointer| body.pointer(pointer).and_then(Value::as_str))
        .any(|value| value == "insufficient_quota")
}

/// The provider's error message from the common shapes: OpenAI
/// `{"error": {"message"}}`, Gemini's array-wrapped `[{"error": {...}}]`,
/// `{"error": "text"}` and `{"message": "text"}`.
fn provider_error_message(body: &Value) -> Option<String> {
    let body = body.as_array().and_then(|items| items.first()).unwrap_or(body);
    let message = body
        .pointer("/error/message")
        .or_else(|| body.get("error").filter(|value| value.is_string()))
        .or_else(|| body.get("message"))
        // FastAPI-style providers (Mistral): `{"detail": "text"}` or
        // `{"detail": [{"msg": "text"}]}`.
        .or_else(|| body.get("detail").filter(|value| value.is_string()))
        .or_else(|| body.pointer("/detail/0/msg"))
        .and_then(Value::as_str)?;
    let reason = sanitize_reason(message);
    (!reason.is_empty()).then_some(reason)
}

/// Untrusted provider text shown in the UI: control characters become spaces,
/// anything that looks like a credential is redacted, and length is capped.
fn sanitize_reason(message: &str) -> String {
    let flattened: String = message
        .chars()
        .map(|character| if character.is_control() { ' ' } else { character })
        .collect();
    let words: Vec<String> = flattened
        .split_whitespace()
        .map(|word| {
            let token =
                word.trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'));
            let looks_secret = token.starts_with("AIza")
                || token.starts_with("sk-")
                || token.starts_with("gsk_")
                || (token.len() >= 32
                    && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
            if looks_secret { "[redacted]".to_owned() } else { word.to_owned() }
        })
        .collect();
    let joined = words.join(" ");
    if joined.chars().count() > MAX_REASON_CHARS {
        let cut: String = joined.chars().take(MAX_REASON_CHARS).collect();
        format!("{cut}…")
    } else {
        joined
    }
}

/// A successful completion without text: report why (e.g. Gemini 2.5 stops
/// with `finish_reason: "length"` when reasoning used the token budget, or
/// a safety block) instead of a generic invalid response.
fn empty_completion_error(body: &Value) -> AiProviderError {
    let finish = body
        .pointer("/choices/0/finish_reason")
        .or_else(|| body.get("done_reason"))
        .and_then(Value::as_str)
        .map(sanitize_reason);
    match finish {
        Some(finish) if !finish.is_empty() => AiProviderError::Rejected {
            status: 200,
            reason: format!("the model returned no text (finish reason: {finish})"),
        },
        _ => AiProviderError::InvalidResponse,
    }
}

fn map_reqwest_error(error: reqwest::Error) -> AiProviderError {
    if error.is_timeout() {
        AiProviderError::Timeout
    } else if error.is_connect() {
        AiProviderError::Network
    } else {
        AiProviderError::InvalidResponse
    }
}

fn map_credential_error(error: CredentialError) -> AiProviderError {
    match error {
        CredentialError::Unavailable => AiProviderError::CredentialUnavailable,
        CredentialError::InvalidKey | CredentialError::InvalidSecret => {
            AiProviderError::InvalidConfig("provider credential is invalid")
        }
        CredentialError::NotFound => AiProviderError::CredentialRequired,
        CredentialError::AlreadyExists | CredentialError::OperationFailed => {
            AiProviderError::InvalidResponse
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_display_names_with_spaces_are_rejected_before_any_request() {
        let mut config = config(ProviderKind::OpenAiCompatible);
        config.model = "Gemini 2.5 Flash".to_owned();
        assert!(
            matches!(config.validate(), Err(AiProviderError::InvalidConfig(reason)) if reason.contains("spaces"))
        );
        config.model = "gemini-2.5-flash".to_owned();
        assert_eq!(config.validate(), Ok(()));
        config.model = "meta-llama/llama-3.3-70b-instruct:free".to_owned();
        assert_eq!(config.validate(), Ok(()));
    }

    #[test]
    fn gemini_style_failures_map_to_specific_errors() {
        // Shapes observed from generativelanguage.googleapis.com (synthetic
        // fake key; no real credential).
        let bad_key = json!([{ "error": { "code": 400,
            "message": "Please pass a valid API key", "status": "INVALID_ARGUMENT" } }]);
        assert_eq!(
            classify_failure(StatusCode::BAD_REQUEST, None, &bad_key),
            AiProviderError::Unauthorized
        );
        let missing_model = json!({ "error": { "code": 404,
            "message": "models/gemini-9 is not found for API version v1beta", "status": "NOT_FOUND" } });
        assert_eq!(
            classify_failure(StatusCode::NOT_FOUND, None, &missing_model),
            AiProviderError::Rejected {
                status: 404,
                reason: "models/gemini-9 is not found for API version v1beta".to_owned(),
            }
        );
        assert_eq!(
            classify_failure(StatusCode::BAD_REQUEST, None, &Value::Null),
            AiProviderError::Rejected { status: 400, reason: "Bad Request".to_owned() }
        );
        assert_eq!(
            classify_failure(StatusCode::TOO_MANY_REQUESTS, Some(7), &json!({})),
            AiProviderError::RateLimited { retry_after_seconds: Some(7) }
        );
        // OpenAI with no credit on the account (synthetic body).
        let no_credit = json!({ "error": { "message": "You exceeded your current quota, please check your plan and billing details.",
            "type": "insufficient_quota", "code": "insufficient_quota" } });
        assert_eq!(
            classify_failure(StatusCode::TOO_MANY_REQUESTS, Some(20), &no_credit),
            AiProviderError::Rejected {
                status: 429,
                reason:
                    "You exceeded your current quota, please check your plan and billing details."
                        .to_owned(),
            }
        );
        // Mistral (FastAPI) shapes, synthetic bodies.
        assert_eq!(
            classify_failure(
                StatusCode::UNAUTHORIZED,
                None,
                &json!({ "detail": "Invalid API Key" })
            ),
            AiProviderError::Unauthorized
        );
        assert_eq!(
            classify_failure(
                StatusCode::UNPROCESSABLE_ENTITY,
                None,
                &json!({ "detail": [{ "loc": ["body", "model"], "msg": "Invalid model: mistral-x" }] })
            ),
            AiProviderError::Rejected {
                status: 422,
                reason: "Invalid model: mistral-x".to_owned()
            }
        );
        assert_eq!(
            classify_failure(StatusCode::BAD_REQUEST, None, &json!({ "error": "plain text" })),
            AiProviderError::Rejected { status: 400, reason: "plain text".to_owned() }
        );
    }

    #[test]
    fn plain_text_success_bodies_are_explained() {
        assert_eq!(
            non_json_error(200, b"OK"),
            AiProviderError::Rejected {
                status: 200,
                reason:
                    "expected a JSON reply but got \"OK\"; check the endpoint URL and the API key"
                        .to_owned(),
            }
        );
        assert_eq!(non_json_error(200, b"  \n"), AiProviderError::InvalidResponse);
    }

    #[test]
    fn provider_reasons_are_sanitized_redacted_and_capped() {
        let reason = sanitize_reason(
            "bad\nkey AIzaSyFAKEFAKEFAKEFAKEFAKEFAKEFAKEFAKE00, sk-fake123 and \
             abcdefghijklmnopqrstuvwxyz0123456789 end",
        );
        assert_eq!(reason, "bad key [redacted] [redacted] and [redacted] end");
        let long = sanitize_reason(&"word ".repeat(100));
        assert_eq!(long.chars().count(), MAX_REASON_CHARS + 1);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn empty_completion_reports_the_finish_reason() {
        let body =
            json!({ "choices": [{ "message": { "content": null }, "finish_reason": "length" }] });
        assert_eq!(
            empty_completion_error(&body),
            AiProviderError::Rejected {
                status: 200,
                reason: "the model returned no text (finish reason: length)".to_owned(),
            }
        );
        assert_eq!(empty_completion_error(&json!({})), AiProviderError::InvalidResponse);
    }
    use wall_e_platform::MockCredentialStore;

    fn config(provider: ProviderKind) -> AiProviderConfig {
        AiProviderConfig {
            provider_id: ProviderId::new("ai-primary").unwrap(),
            provider,
            endpoint: if provider == ProviderKind::Ollama {
                String::new()
            } else {
                "https://example.invalid/v1".to_owned()
            },
            model: "synthetic-model".to_owned(),
            enabled: true,
            timeout: Duration::from_secs(5),
            models_url: None,
        }
    }

    #[tokio::test]
    async fn mock_provider_is_deterministic_and_offline() {
        let engine = AiProviderEngine::new(Arc::new(MockCredentialStore::new()));
        let result = engine
            .complete(&config(ProviderKind::Mock), "synthetic prompt", &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(result.provider, ProviderKind::Mock);
        assert!(result.text.contains("synthetic prompt"));
    }

    #[tokio::test]
    async fn disabled_and_cancelled_requests_fail_before_provider_use() {
        let engine = AiProviderEngine::new(Arc::new(MockCredentialStore::new()));
        let mut disabled = config(ProviderKind::Mock);
        disabled.enabled = false;
        assert_eq!(
            engine.test_connection(&disabled, &CancellationToken::new()).await,
            Err(AiProviderError::Disabled)
        );
        let cancellation = CancellationToken::new();
        cancellation.cancel();
        assert_eq!(
            engine.complete(&config(ProviderKind::Mock), "prompt", &cancellation).await,
            Err(AiProviderError::Cancelled)
        );
    }

    #[test]
    fn endpoints_are_tls_or_explicitly_loopback() {
        assert!(
            validated_base_url(ProviderKind::OpenAiCompatible, "https://api.example.test/v1")
                .is_ok()
        );
        assert!(validated_base_url(ProviderKind::Ollama, "http://127.0.0.1:11434").is_ok());
        assert!(
            validated_base_url(ProviderKind::OpenAiCompatible, "http://public.example.test")
                .is_err()
        );
        assert!(
            validated_base_url(ProviderKind::OpenAiCompatible, "https://user:pass@example.test")
                .is_err()
        );
    }

    #[test]
    fn provider_keys_are_scoped_by_provider_kind() {
        let id = ProviderId::new("ai-primary").unwrap();
        let openai = AiProviderEngine::<MockCredentialStore>::credential_key(
            &id,
            ProviderKind::OpenAiCompatible,
        )
        .unwrap();
        let ollama =
            AiProviderEngine::<MockCredentialStore>::credential_key(&id, ProviderKind::Ollama)
                .unwrap();
        assert_ne!(openai, ollama);
    }

    struct ScriptedProvider;

    #[async_trait]
    impl AiProvider for ScriptedProvider {
        fn kind(&self) -> ProviderKind {
            ProviderKind::Ollama
        }

        async fn test_connection(
            &self,
            _config: &AiProviderConfig,
            _api_key: Option<&SecretValue>,
            _cancellation: &CancellationToken,
        ) -> Result<(), AiProviderError> {
            Ok(())
        }

        async fn complete(
            &self,
            config: &AiProviderConfig,
            _api_key: Option<&SecretValue>,
            _messages: &[AiMessage],
            _cancellation: &CancellationToken,
        ) -> Result<AiResponse, AiProviderError> {
            match config.model.as_str() {
                "limited" => Err(AiProviderError::RateLimited { retry_after_seconds: Some(5) }),
                "bad-key" => Err(AiProviderError::Unauthorized),
                "bad-input" => Err(AiProviderError::InvalidConfig("prompt is invalid")),
                model => Ok(AiResponse {
                    provider: ProviderKind::Ollama,
                    model: model.to_owned(),
                    text: "ok".to_owned(),
                }),
            }
        }

        async fn list_models(
            &self,
            _config: &AiProviderConfig,
            _api_key: Option<&SecretValue>,
            _cancellation: &CancellationToken,
        ) -> Result<Vec<String>, AiProviderError> {
            Ok(vec![])
        }
    }

    fn scripted(model: &str) -> AiProviderConfig {
        AiProviderConfig { model: model.to_owned(), ..config(ProviderKind::Ollama) }
    }

    #[tokio::test]
    async fn fallback_skips_rate_limited_and_rejected_keys_in_order() {
        let engine = AiProviderEngine::new(Arc::new(MockCredentialStore::new()))
            .with_provider(Arc::new(ScriptedProvider));
        let mut disabled = scripted("disabled-but-fine");
        disabled.enabled = false;
        let configs = [scripted("limited"), disabled, scripted("bad-key"), scripted("good")];
        let messages = [AiMessage::new(AiRole::User, "hello")];
        let result = engine
            .complete_with_fallback(&configs, &messages, &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(result.index, 3);
        assert_eq!(result.response.model, "good");
        assert_eq!(
            result.skipped,
            vec![
                (0, AiProviderError::RateLimited { retry_after_seconds: Some(5) }),
                (2, AiProviderError::Unauthorized)
            ]
        );
    }

    #[tokio::test]
    async fn fallback_stops_on_invalid_input_and_reports_the_last_failure() {
        let engine = AiProviderEngine::new(Arc::new(MockCredentialStore::new()))
            .with_provider(Arc::new(ScriptedProvider));
        let messages = [AiMessage::new(AiRole::User, "hello")];
        assert_eq!(
            engine
                .complete_with_fallback(
                    &[scripted("bad-input"), scripted("good")],
                    &messages,
                    &CancellationToken::new()
                )
                .await,
            Err(AiProviderError::InvalidConfig("prompt is invalid"))
        );
        assert_eq!(
            engine
                .complete_with_fallback(
                    &[scripted("limited")],
                    &messages,
                    &CancellationToken::new()
                )
                .await,
            Err(AiProviderError::RateLimited { retry_after_seconds: Some(5) })
        );
        assert_eq!(
            engine.complete_with_fallback(&[], &messages, &CancellationToken::new()).await,
            Err(AiProviderError::Disabled)
        );
    }

    #[test]
    fn model_lists_are_parsed_from_every_provider_shape() {
        assert_eq!(
            parse_model_list(&json!({"data": [{"id": "b"}, {"id": "a"}, {"id": "a"}]})),
            vec!["a", "b"]
        );
        assert_eq!(
            parse_model_list(&json!([{"id": "openai/gpt-4.1"}, {"name": "x"}])),
            vec!["openai/gpt-4.1", "x"]
        );
        assert_eq!(
            parse_model_list(&json!({"models": [{"name": "llama3.2:latest"}]})),
            vec!["llama3.2:latest"]
        );
        assert_eq!(
            parse_model_list(&json!({"data": [{"id": "models/gemini-2.5-flash"}]})),
            vec!["gemini-2.5-flash"]
        );
        let long = "m".repeat(MAX_MODEL_CHARS + 1);
        assert!(parse_model_list(&json!({"data": [{"id": long}, {"id": "a\nb"}, {}]})).is_empty());
        assert!(parse_model_list(&json!({"unexpected": true})).is_empty());
    }

    #[test]
    fn chat_messages_are_bounded() {
        assert!(validate_messages(&[]).is_err());
        assert!(validate_messages(&[AiMessage::new(AiRole::User, "  ")]).is_err());
        assert!(
            validate_messages(&[AiMessage::new(AiRole::User, "x".repeat(MAX_PROMPT_CHARS + 1))])
                .is_err()
        );
        assert!(
            validate_messages(&[
                AiMessage::new(AiRole::System, "Draft a reply"),
                AiMessage::new(AiRole::User, "hello"),
            ])
            .is_ok()
        );
    }

    #[test]
    fn connections_have_separate_vault_entries() {
        let first = ProviderId::new("ai-conn-1").unwrap();
        let second = ProviderId::new("ai-conn-2").unwrap();
        let a = AiProviderEngine::<MockCredentialStore>::credential_key(
            &first,
            ProviderKind::OpenAiCompatible,
        )
        .unwrap();
        let b = AiProviderEngine::<MockCredentialStore>::credential_key(
            &second,
            ProviderKind::OpenAiCompatible,
        )
        .unwrap();
        assert_ne!(a, b);
    }
}
