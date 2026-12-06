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

const DEFAULT_OLLAMA_ENDPOINT: &str = "http://127.0.0.1:11434";
const MAX_PROMPT_CHARS: usize = 64_000;
const MAX_RESPONSE_BYTES: usize = 1_048_576;
const MAX_RESPONSE_CHARS: usize = 64_000;
const MAX_MODEL_CHARS: usize = 128;
const MAX_ENDPOINT_CHARS: usize = 2_048;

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
    pub provider_id: ProviderId,
    pub provider: ProviderKind,
    pub endpoint: String,
    pub model: String,
    pub enabled: bool,
    pub timeout: Duration,
}

impl AiProviderConfig {
    pub fn validate(&self) -> Result<(), AiProviderError> {
        if self.model.is_empty()
            || self.model.chars().count() > MAX_MODEL_CHARS
            || self.model.chars().any(char::is_control)
        {
            return Err(AiProviderError::InvalidConfig("model is invalid"));
        }
        if !(Duration::from_secs(1)..=Duration::from_secs(120)).contains(&self.timeout) {
            return Err(AiProviderError::InvalidConfig("timeout is outside 1..120 seconds"));
        }
        if self.endpoint.chars().count() > MAX_ENDPOINT_CHARS
            || self.endpoint.chars().any(char::is_control)
        {
            return Err(AiProviderError::InvalidConfig("endpoint is invalid"));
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
        prompt: &str,
        cancellation: &CancellationToken,
    ) -> Result<AiResponse, AiProviderError>;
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

    async fn json_response(response: Response) -> Result<Value, AiProviderError> {
        let bytes = response.bytes().await.map_err(map_reqwest_error)?;
        if bytes.len() > MAX_RESPONSE_BYTES {
            return Err(AiProviderError::InvalidResponse);
        }
        serde_json::from_slice(&bytes).map_err(|_| AiProviderError::InvalidResponse)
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
        let path = match self.kind {
            ProviderKind::OpenAiCompatible => "/models",
            ProviderKind::Ollama => "/api/tags",
            ProviderKind::Mock => return Ok(()),
        };
        let request = self.authenticated(self.client.get(self.url(config, path)?), api_key);
        let response = self.send(request, config, cancellation).await?;
        ensure_success(&response)?;
        let _ = Self::json_response(response).await?;
        Ok(())
    }

    async fn complete(
        &self,
        config: &AiProviderConfig,
        api_key: Option<&SecretValue>,
        prompt: &str,
        cancellation: &CancellationToken,
    ) -> Result<AiResponse, AiProviderError> {
        config.validate()?;
        validate_prompt(prompt)?;
        let request = match self.kind {
            ProviderKind::OpenAiCompatible => {
                let body = json!({
                    "model": config.model,
                    "messages": [{"role": "user", "content": prompt}],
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
                    "messages": [{"role": "user", "content": prompt}],
                    "stream": false,
                });
                self.authenticated(self.client.post(self.url(config, "/api/chat")?), api_key)
                    .json(&body)
            }
            ProviderKind::Mock => return Err(AiProviderError::InvalidConfig("wrong provider")),
        };
        let response = self.send(request, config, cancellation).await?;
        ensure_success(&response)?;
        let body = Self::json_response(response).await?;
        let text = match self.kind {
            ProviderKind::OpenAiCompatible => {
                body.pointer("/choices/0/message/content").and_then(Value::as_str)
            }
            ProviderKind::Ollama => body.pointer("/message/content").and_then(Value::as_str),
            ProviderKind::Mock => None,
        }
        .ok_or(AiProviderError::InvalidResponse)?
        .to_owned();
        if text.chars().count() > MAX_RESPONSE_CHARS {
            return Err(AiProviderError::InvalidResponse);
        }
        Ok(AiResponse { provider: self.kind, model: config.model.clone(), text })
    }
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
        prompt: &str,
        cancellation: &CancellationToken,
    ) -> Result<AiResponse, AiProviderError> {
        config.validate()?;
        validate_prompt(prompt)?;
        if cancellation.is_cancelled() {
            return Err(AiProviderError::Cancelled);
        }
        Ok(AiResponse {
            provider: ProviderKind::Mock,
            model: config.model.clone(),
            text: format!("Synthetic mock response: {prompt}"),
        })
    }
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
        provider.complete(config, credential.as_ref(), prompt, cancellation).await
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

fn ensure_success(response: &Response) -> Result<(), AiProviderError> {
    match response.status() {
        status if status.is_success() => Ok(()),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(AiProviderError::Unauthorized),
        StatusCode::TOO_MANY_REQUESTS => Err(AiProviderError::RateLimited {
            retry_after_seconds: response
                .headers()
                .get("retry-after")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse().ok()),
        }),
        StatusCode::REQUEST_TIMEOUT
        | StatusCode::BAD_GATEWAY
        | StatusCode::SERVICE_UNAVAILABLE
        | StatusCode::GATEWAY_TIMEOUT => Err(AiProviderError::Unavailable),
        _ => Err(AiProviderError::InvalidResponse),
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
}
