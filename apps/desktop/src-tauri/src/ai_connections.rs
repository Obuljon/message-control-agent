//! Saved AI connections (several keys and providers), their order for
//! fallback, and the owner's Telegram-to-AI access choices.
//!
//! Only non-secret metadata is written to `ai-connections.json`; each API key
//! lives in the OS credential vault under its own connection identifier.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use wall_e_adapter_ai::{
    AiProviderConfig, AiProviderEngine, AiProviderError, PricingTier, ProviderKind, ProviderPreset,
    provider_preset,
};
use wall_e_core::{ProviderId, SecretValue};
use wall_e_platform::OsCredentialStore;

use crate::ai_pool::{AiPool, RequestRegistry};

const STORE_VERSION: u32 = 1;
const MAX_CONNECTIONS: usize = 64;
const MAX_LABEL_CHARS: usize = 64;
const MAX_MODEL_CHARS: usize = 128;
const MAX_TELEGRAM_AI_CHATS: usize = 1_000;
const MAX_TELEGRAM_OFF_CHATS: usize = 5_000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AiConnection {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) preset_id: String,
    pub(crate) endpoint: String,
    pub(crate) model: String,
    pub(crate) enabled: bool,
    /// How many requests this connection may run at once (ADR-0036, 1-8).
    #[serde(default = "crate::ai_pool::default_max_concurrent")]
    pub(crate) max_concurrent: u8,
}

pub(crate) const AUTO_REPLY_DEFAULT_DELAY_SECONDS: u32 = 20;
pub(crate) const AUTO_REPLY_MIN_DELAY_SECONDS: u32 = 5;
pub(crate) const AUTO_REPLY_MAX_DELAY_SECONDS: u32 = 600;

fn default_delay() -> u32 {
    AUTO_REPLY_DEFAULT_DELAY_SECONDS
}

fn default_true() -> bool {
    true
}

/// Owner settings for replies WALL-E sends on the owner's behalf.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AutoReplySettings {
    #[serde(default)]
    pub(crate) enabled: bool,
    /// Wait after the last incoming message, so a burst gets one reply and
    /// the owner has time to answer personally.
    #[serde(default = "default_delay")]
    pub(crate) delay_seconds: u32,
    /// Prefix automatic replies with "WALL-E:" so recipients know AI wrote them.
    #[serde(default = "default_true")]
    pub(crate) marker: bool,
    /// The owner's extra instructions for automatic replies (ADR-0030), such
    /// as tone or style. They cannot override the fixed reply rules.
    #[serde(default)]
    pub(crate) custom_prompt: String,
    /// Also reply in one-to-one chats with people whose AI mode the owner
    /// never chose (owner decision, 2026-12-13, amending ADR-0027). Chats the
    /// owner set to Off or Suggest are not affected; bots, channels, groups,
    /// Saved Messages and Telegram service chats are never answered this way.
    #[serde(default)]
    pub(crate) everyone: bool,
}

pub(crate) const MAX_CUSTOM_PROMPT_CHARS: usize = 2_000;

impl Default for AutoReplySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            delay_seconds: AUTO_REPLY_DEFAULT_DELAY_SECONDS,
            marker: true,
            custom_prompt: String::new(),
            everyone: false,
        }
    }
}

pub(crate) const MAX_DECISION_TARGETS: usize = 2;
pub(crate) const MAX_DECISION_RULES_CHARS: usize = 2_000;
pub(crate) const MAX_HOLDING_MESSAGE_CHARS: usize = 300;
pub(crate) const MAX_REMINDER_MINUTES: u32 = 1_440;

fn default_reminder() -> u32 {
    30
}

fn default_holding_message() -> String {
    "Bu haqida egamdan so'rab, keyin aytaman.".to_owned()
}

fn default_language() -> String {
    "uz".to_owned()
}

/// When AI meets a question only the owner can decide, it asks the owner at
/// up to two Telegram targets instead of answering (ADR-0028).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DecisionSettings {
    #[serde(default)]
    pub(crate) enabled: bool,
    /// `me` (Saved Messages), `@username` or a numeric user ID.
    #[serde(default)]
    pub(crate) targets: Vec<String>,
    /// Sent to the other person while waiting; empty means stay silent.
    #[serde(default = "default_holding_message")]
    pub(crate) holding_message: String,
    /// Minutes before one reminder is sent; 0 disables reminders.
    #[serde(default = "default_reminder")]
    pub(crate) reminder_minutes: u32,
    /// Owner rules about what always needs their decision.
    #[serde(default)]
    pub(crate) rules: String,
    /// Language of notification texts: `uz`, `ru` or `en`.
    #[serde(default = "default_language")]
    pub(crate) language: String,
}

impl Default for DecisionSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            targets: Vec::new(),
            holding_message: default_holding_message(),
            reminder_minutes: default_reminder(),
            rules: String::new(),
            language: default_language(),
        }
    }
}

impl DecisionSettings {
    pub(crate) fn validated(mut self) -> Result<Self, String> {
        self.targets = self
            .targets
            .iter()
            .map(|target| target.trim().to_owned())
            .filter(|target| !target.is_empty())
            .collect();
        self.targets.dedup();
        if self.targets.len() > MAX_DECISION_TARGETS {
            return Err(format!("at most {MAX_DECISION_TARGETS} accounts can be notified"));
        }
        for target in &self.targets {
            wall_e_adapter_telegram::TelegramNotifyTarget::parse(target).map_err(|_| {
                format!("\"{target}\" is not valid; use me, @username or a numeric user ID")
            })?;
        }
        if self.enabled && self.targets.is_empty() {
            return Err("add at least one account to notify".to_owned());
        }
        self.holding_message = self.holding_message.trim().to_owned();
        if self.holding_message.chars().count() > MAX_HOLDING_MESSAGE_CHARS
            || self.holding_message.chars().any(char::is_control)
        {
            return Err(format!(
                "the waiting message must be at most {MAX_HOLDING_MESSAGE_CHARS} characters on one line"
            ));
        }
        self.rules = self.rules.trim().to_owned();
        if self.rules.chars().count() > MAX_DECISION_RULES_CHARS {
            return Err(format!("rules must be at most {MAX_DECISION_RULES_CHARS} characters"));
        }
        if self.reminder_minutes > MAX_REMINDER_MINUTES {
            return Err(format!("the reminder must be at most {MAX_REMINDER_MINUTES} minutes"));
        }
        if !matches!(self.language.as_str(), "uz" | "ru" | "en") {
            self.language = default_language();
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TelegramChatAiMode {
    Off,
    Suggest,
    Auto,
}

/// What the owner allowed AI to do with Telegram. Off by default. `chats`
/// (as `account_id:chat_id`) may be read for suggestions; `auto_chats`, a
/// subset, get automatic replies when `auto_reply.enabled` is also on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TelegramAiAccess {
    pub(crate) enabled: bool,
    #[serde(default)]
    pub(crate) chats: BTreeSet<String>,
    #[serde(default)]
    pub(crate) auto_chats: BTreeSet<String>,
    /// Chats the owner explicitly set to Off. They differ from chats whose
    /// mode was never chosen, which `auto_reply.everyone` may answer.
    #[serde(default)]
    pub(crate) off_chats: BTreeSet<String>,
    #[serde(default)]
    pub(crate) auto_reply: AutoReplySettings,
    #[serde(default)]
    pub(crate) decisions: DecisionSettings,
}

impl TelegramAiAccess {
    pub(crate) fn chat_key(account_id: &str, chat_id: &str) -> String {
        format!("{account_id}:{chat_id}")
    }

    pub(crate) fn allows(&self, account_id: &str, chat_id: &str) -> bool {
        self.enabled && self.chats.contains(&Self::chat_key(account_id, chat_id))
    }

    pub(crate) fn allows_auto_reply(&self, account_id: &str, chat_id: &str) -> bool {
        self.allows(account_id, chat_id)
            && self.auto_reply.enabled
            && self.auto_chats.contains(&Self::chat_key(account_id, chat_id))
    }

    /// A chat whose AI mode the owner never chose may get automatic replies
    /// when "reply to everyone" is on. Only one-to-one chats qualify here
    /// (TDLib group and channel IDs are negative); whether the other side is
    /// a real person is checked with Telegram before every reply.
    pub(crate) fn allows_unset_chat_auto_reply(&self, account_id: &str, chat_id: &str) -> bool {
        let key = Self::chat_key(account_id, chat_id);
        self.enabled
            && self.auto_reply.enabled
            && self.auto_reply.everyone
            && chat_id.parse::<i64>().is_ok_and(|id| id > 0)
            && !self.chats.contains(&key)
            && !self.auto_chats.contains(&key)
            && !self.off_chats.contains(&key)
    }

    #[cfg(test)]
    pub(crate) fn mode(&self, account_id: &str, chat_id: &str) -> TelegramChatAiMode {
        let key = Self::chat_key(account_id, chat_id);
        if self.auto_chats.contains(&key) {
            TelegramChatAiMode::Auto
        } else if self.chats.contains(&key) {
            TelegramChatAiMode::Suggest
        } else {
            TelegramChatAiMode::Off
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AiStoreFile {
    #[serde(default)]
    pub(crate) version: u32,
    /// Order is the fallback priority: the first enabled connection is tried
    /// first.
    #[serde(default)]
    pub(crate) connections: Vec<AiConnection>,
    #[serde(default)]
    pub(crate) telegram: TelegramAiAccess,
    /// The owner's answer list for automatic replies (ADR-0029).
    #[serde(default)]
    pub(crate) answers: Vec<crate::ai_answers::AnswerEntry>,
    /// The assistant's aliases and last choices (ADR-0039 amendment 1);
    /// never sent to an AI provider.
    #[serde(default)]
    pub(crate) assistant: crate::assistant::memory::AssistantMemory,
}

/// What the UI sends to create or update a connection.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct AiConnectionInput {
    pub(crate) label: String,
    pub(crate) preset_id: String,
    #[serde(default)]
    pub(crate) endpoint: String,
    pub(crate) model: String,
    pub(crate) enabled: bool,
    #[serde(default = "crate::ai_pool::default_max_concurrent")]
    pub(crate) max_concurrent: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AiHealthState {
    Ready,
    RateLimited,
    KeyRejected,
    Unreachable,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct AiHealth {
    pub(crate) state: AiHealthState,
    pub(crate) message: String,
    pub(crate) checked_at_ms: i64,
}

/// A connection as the UI sees it: metadata, preset facts and health, never
/// the key itself.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct AiConnectionView {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) preset_id: String,
    pub(crate) provider_name: String,
    pub(crate) kind: ProviderKind,
    pub(crate) pricing: PricingTier,
    pub(crate) endpoint: String,
    pub(crate) model: String,
    pub(crate) enabled: bool,
    pub(crate) priority: usize,
    pub(crate) requires_api_key: bool,
    pub(crate) api_key_configured: bool,
    pub(crate) free_tier_data_use_warning: bool,
    pub(crate) health: Option<AiHealth>,
    /// Why the provider can no longer be used, when it shut the service down.
    pub(crate) retired: Option<String>,
    /// Parallel requests allowed, and how many run right now (ADR-0036).
    pub(crate) max_concurrent: u8,
    pub(crate) busy: u8,
    /// When the connection may be used again after an error; with
    /// `cooldown_until_owner` it waits for the owner to edit or re-test it.
    pub(crate) cooldown_until_ms: Option<i64>,
    pub(crate) cooldown_until_owner: bool,
}

/// One connection's live load (ADR-0036).
#[derive(Debug, Clone, Serialize)]
pub(crate) struct AiPoolUsage {
    pub(crate) id: String,
    pub(crate) max_concurrent: u8,
    pub(crate) busy: u8,
    pub(crate) cooldown_until_ms: Option<i64>,
    pub(crate) cooldown_until_owner: bool,
}

pub(crate) fn health_from_error(error: &AiProviderError, message: String, now_ms: i64) -> AiHealth {
    let state = match error {
        AiProviderError::RateLimited { .. } => AiHealthState::RateLimited,
        AiProviderError::Unauthorized | AiProviderError::CredentialRequired => {
            AiHealthState::KeyRejected
        }
        AiProviderError::Network | AiProviderError::Timeout | AiProviderError::Unavailable => {
            AiHealthState::Unreachable
        }
        _ => AiHealthState::Error,
    };
    AiHealth { state, message, checked_at_ms: now_ms }
}

fn clean_text(value: &str, max: usize, what: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max || value.chars().any(char::is_control) {
        return Err(format!("{what} must be between 1 and {max} characters"));
    }
    Ok(value.to_owned())
}

/// Validates input against its preset. A fixed-endpoint preset always uses
/// the preset URL, whatever the UI sent.
pub(crate) fn normalize_input(
    input: &AiConnectionInput,
) -> Result<(&'static ProviderPreset, AiConnectionInput), String> {
    let preset = provider_preset(input.preset_id.trim())
        .ok_or_else(|| "the AI provider is not supported".to_owned())?;
    if let Some(reason) = preset.retired {
        return Err(reason.to_owned());
    }
    let label = clean_text(&input.label, MAX_LABEL_CHARS, "connection name")?;
    if !(crate::ai_pool::MIN_CONCURRENT..=crate::ai_pool::MAX_CONCURRENT)
        .contains(&input.max_concurrent)
    {
        return Err(format!(
            "parallel requests must be between {} and {}",
            crate::ai_pool::MIN_CONCURRENT,
            crate::ai_pool::MAX_CONCURRENT
        ));
    }
    let model = clean_text(&input.model, MAX_MODEL_CHARS, "model")?;
    if model.chars().any(char::is_whitespace) {
        return Err(
            "the model ID must not contain spaces: use an ID such as gemini-3.5-flash-lite, \
             not the display name (Load models lists the valid IDs)"
                .to_owned(),
        );
    }
    let endpoint = if preset.endpoint_editable {
        let endpoint = input.endpoint.trim();
        let endpoint = if endpoint.is_empty() { preset.base_url } else { endpoint };
        if endpoint.is_empty() {
            return Err("an endpoint URL is required for this provider".to_owned());
        }
        if endpoint.contains("ACCOUNT_ID") {
            return Err("replace ACCOUNT_ID in the endpoint with your account ID".to_owned());
        }
        endpoint.trim_end_matches('/').to_owned()
    } else {
        preset.base_url.to_owned()
    };
    Ok((
        preset,
        AiConnectionInput {
            label,
            preset_id: preset.id.to_owned(),
            endpoint,
            model,
            enabled: input.enabled,
            max_concurrent: input.max_concurrent,
        },
    ))
}

pub(crate) fn provider_config(
    preset: &ProviderPreset,
    id: &str,
    endpoint: &str,
    model: &str,
    enabled: bool,
) -> Result<AiProviderConfig, String> {
    Ok(AiProviderConfig {
        provider_id: ProviderId::new(id.to_owned())
            .map_err(|_| "AI connection identifier is invalid".to_owned())?,
        provider: preset.kind,
        endpoint: endpoint.to_owned(),
        model: model.to_owned(),
        enabled,
        timeout: REQUEST_TIMEOUT,
        models_url: preset.models_url.map(ToOwned::to_owned),
    })
}

pub(crate) fn load_store(path: &Path) -> AiStoreFile {
    let Ok(bytes) = std::fs::read(path) else {
        return AiStoreFile { version: STORE_VERSION, ..AiStoreFile::default() };
    };
    let mut store: AiStoreFile = serde_json::from_slice(&bytes).unwrap_or_default();
    // Drop entries this build cannot use rather than failing startup.
    store.connections.retain(|connection| provider_preset(&connection.preset_id).is_some());
    store.connections.truncate(MAX_CONNECTIONS);
    for connection in &mut store.connections {
        connection.max_concurrent = crate::ai_pool::clamp_concurrent(connection.max_concurrent);
    }
    store.version = STORE_VERSION;
    store
}

pub(crate) fn save_store(path: &Path, store: &AiStoreFile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|_| "AI settings directory could not be created".to_owned())?;
    }
    let bytes = serde_json::to_vec_pretty(store)
        .map_err(|_| "AI settings could not be serialized".to_owned())?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes).map_err(|_| "AI settings could not be saved".to_owned())?;
    std::fs::rename(&temporary, path).map_err(|_| "AI settings could not be saved".to_owned())
}

pub(crate) fn new_connection_id() -> Result<String, String> {
    let mut bytes = [0_u8; 8];
    getrandom::fill(&mut bytes)
        .map_err(|_| "a new AI connection could not be created".to_owned())?;
    Ok(format!("ai-{}", hex::encode(bytes)))
}

pub(crate) struct AiRuntime {
    pub(crate) engine: AiProviderEngine<OsCredentialStore>,
    pub(crate) store: AiStoreFile,
    store_path: Option<PathBuf>,
    pub(crate) health: BTreeMap<String, AiHealth>,
    /// Capacity, cooldowns and dispatch across connections (ADR-0036).
    pub(crate) pool: Arc<Mutex<AiPool>>,
    /// Cancellation tokens of the AI requests in flight.
    pub(crate) requests: RequestRegistry,
}

impl AiRuntime {
    pub(crate) fn load(store_path: Option<PathBuf>) -> Self {
        let store = store_path.as_deref().map(load_store).unwrap_or_default();
        Self {
            engine: AiProviderEngine::new(Arc::new(OsCredentialStore)),
            store,
            store_path,
            health: BTreeMap::new(),
            pool: Arc::new(Mutex::new(AiPool::default())),
            requests: RequestRegistry::default(),
        }
    }

    pub(crate) fn persist(&self) -> Result<(), String> {
        match &self.store_path {
            Some(path) => save_store(path, &self.store),
            None => Ok(()),
        }
    }

    pub(crate) fn connection(&self, id: &str) -> Result<&AiConnection, String> {
        self.store
            .connections
            .iter()
            .find(|connection| connection.id == id)
            .ok_or_else(|| "the AI connection was not found".to_owned())
    }

    pub(crate) fn config_for(&self, connection: &AiConnection) -> Result<AiProviderConfig, String> {
        let preset = provider_preset(&connection.preset_id)
            .ok_or_else(|| "the AI provider is not supported".to_owned())?;
        // A retired provider is never called; the fallback chain skips it.
        if let Some(reason) = preset.retired {
            return Err(reason.to_owned());
        }
        provider_config(
            preset,
            &connection.id,
            &connection.endpoint,
            &connection.model,
            connection.enabled,
        )
    }

    /// Enabled connections in priority order, with their provider configs.
    pub(crate) fn fallback_chain(&self) -> Vec<(AiConnection, AiProviderConfig)> {
        self.store
            .connections
            .iter()
            .filter(|connection| connection.enabled)
            .filter_map(|connection| {
                self.config_for(connection).ok().map(|config| (connection.clone(), config))
            })
            .collect()
    }

    pub(crate) fn views(&self) -> Vec<AiConnectionView> {
        let now_ms = crate::telegram_now_ms();
        let pool = self.pool.lock().ok();
        self.store
            .connections
            .iter()
            .enumerate()
            .filter_map(|(priority, connection)| {
                let preset = provider_preset(&connection.preset_id)?;
                let cooldown = pool.as_ref().and_then(|pool| pool.cooldown(&connection.id, now_ms));
                let api_key_configured = ProviderId::new(connection.id.clone())
                    .ok()
                    .and_then(|id| self.engine.api_key_configured(&id, preset.kind).ok())
                    .unwrap_or(false);
                Some(AiConnectionView {
                    id: connection.id.clone(),
                    label: connection.label.clone(),
                    preset_id: connection.preset_id.clone(),
                    provider_name: preset.name.to_owned(),
                    kind: preset.kind,
                    pricing: preset.pricing,
                    endpoint: connection.endpoint.clone(),
                    model: connection.model.clone(),
                    enabled: connection.enabled,
                    priority,
                    requires_api_key: preset.requires_api_key,
                    api_key_configured,
                    free_tier_data_use_warning: preset.free_tier_data_use_warning,
                    health: self.health.get(&connection.id).cloned(),
                    retired: preset.retired.map(ToOwned::to_owned),
                    max_concurrent: connection.max_concurrent,
                    busy: pool.as_ref().map_or(0, |pool| pool.busy(&connection.id)),
                    cooldown_until_ms: cooldown.and_then(|cooldown| cooldown.until_ms),
                    cooldown_until_owner: cooldown
                        .is_some_and(|cooldown| cooldown.until_ms.is_none()),
                })
            })
            .collect()
    }

    /// Live load and cooldowns per connection, without touching the
    /// credential vault, so the AI Models page can refresh it often.
    pub(crate) fn pool_usage(&self) -> Vec<AiPoolUsage> {
        let now_ms = crate::telegram_now_ms();
        let Ok(pool) = self.pool.lock() else {
            return Vec::new();
        };
        self.store
            .connections
            .iter()
            .map(|connection| {
                let cooldown = pool.cooldown(&connection.id, now_ms);
                AiPoolUsage {
                    id: connection.id.clone(),
                    max_concurrent: connection.max_concurrent,
                    busy: pool.busy(&connection.id),
                    cooldown_until_ms: cooldown.and_then(|cooldown| cooldown.until_ms),
                    cooldown_until_owner: cooldown
                        .is_some_and(|cooldown| cooldown.until_ms.is_none()),
                }
            })
            .collect()
    }

    fn save_key(&self, preset: &ProviderPreset, id: &str, api_key: &str) -> Result<(), String> {
        let secret =
            SecretValue::new(api_key.trim()).map_err(|_| "the API key is invalid".to_owned())?;
        let provider_id = ProviderId::new(id.to_owned())
            .map_err(|_| "AI connection identifier is invalid".to_owned())?;
        self.engine.save_api_key(&provider_id, preset.kind, &secret).map_err(map_ai_store_error)
    }

    pub(crate) fn create(
        &mut self,
        input: &AiConnectionInput,
        api_key: &str,
    ) -> Result<String, String> {
        if self.store.connections.len() >= MAX_CONNECTIONS {
            return Err(format!("at most {MAX_CONNECTIONS} AI connections can be saved"));
        }
        let (preset, input) = normalize_input(input)?;
        let id = new_connection_id()?;
        provider_config(preset, &id, &input.endpoint, &input.model, input.enabled)?
            .validate()
            .map_err(map_ai_store_error)?;
        if preset.requires_api_key && api_key.trim().is_empty() {
            return Err("an API key is required for this provider".to_owned());
        }
        if !api_key.trim().is_empty() {
            self.save_key(preset, &id, api_key)?;
        }
        self.store.connections.push(AiConnection {
            id: id.clone(),
            label: input.label,
            preset_id: input.preset_id,
            endpoint: input.endpoint,
            model: input.model,
            enabled: input.enabled,
            max_concurrent: input.max_concurrent,
        });
        if let Err(error) = self.persist() {
            self.store.connections.pop();
            self.remove_key(preset, &id);
            return Err(error);
        }
        Ok(id)
    }

    /// Updates metadata; an empty `api_key` keeps the stored key. The
    /// provider of an existing connection cannot change.
    pub(crate) fn update(
        &mut self,
        id: &str,
        input: &AiConnectionInput,
        api_key: &str,
    ) -> Result<(), String> {
        let existing = self.connection(id)?.clone();
        let (preset, input) = normalize_input(&AiConnectionInput {
            preset_id: existing.preset_id.clone(),
            ..input.clone()
        })?;
        provider_config(preset, id, &input.endpoint, &input.model, input.enabled)?
            .validate()
            .map_err(map_ai_store_error)?;
        if !api_key.trim().is_empty() {
            self.save_key(preset, id, api_key)?;
        }
        let previous = self.store.clone();
        if let Some(connection) = self.store.connections.iter_mut().find(|item| item.id == id) {
            connection.label = input.label;
            connection.endpoint = input.endpoint;
            connection.model = input.model;
            connection.enabled = input.enabled;
            connection.max_concurrent = input.max_concurrent;
        }
        self.health.remove(id);
        // Editing a connection is the owner's answer to a rejected key.
        if let Ok(mut pool) = self.pool.lock() {
            pool.clear_cooldown(id);
        }
        self.persist().inspect_err(|_| self.store = previous)
    }

    fn remove_key(&self, preset: &ProviderPreset, id: &str) {
        if let Ok(provider_id) = ProviderId::new(id.to_owned()) {
            let _ = self.engine.remove_api_key(&provider_id, preset.kind);
        }
    }

    pub(crate) fn delete(&mut self, id: &str) -> Result<(), String> {
        let connection = self.connection(id)?.clone();
        let previous = self.store.clone();
        self.store.connections.retain(|item| item.id != id);
        self.persist().inspect_err(|_| self.store = previous)?;
        if let Some(preset) = provider_preset(&connection.preset_id) {
            self.remove_key(preset, id);
        }
        self.health.remove(id);
        if let Ok(mut pool) = self.pool.lock() {
            pool.forget(id);
        }
        Ok(())
    }

    /// Moves a connection one place up (towards first in the fallback order)
    /// or down.
    pub(crate) fn reorder(&mut self, id: &str, up: bool) -> Result<(), String> {
        let index = self
            .store
            .connections
            .iter()
            .position(|connection| connection.id == id)
            .ok_or_else(|| "the AI connection was not found".to_owned())?;
        let target = if up { index.checked_sub(1) } else { Some(index + 1) };
        let Some(target) = target.filter(|target| *target < self.store.connections.len()) else {
            return Ok(());
        };
        let previous = self.store.clone();
        self.store.connections.swap(index, target);
        self.persist().inspect_err(|_| self.store = previous)
    }

    pub(crate) fn set_telegram_access(&mut self, enabled: bool) -> Result<(), String> {
        let previous = self.store.clone();
        self.store.telegram.enabled = enabled;
        self.persist().inspect_err(|_| self.store = previous)
    }

    pub(crate) fn set_telegram_chat_mode(
        &mut self,
        account_id: &str,
        chat_id: &str,
        mode: TelegramChatAiMode,
    ) -> Result<(), String> {
        let key = TelegramAiAccess::chat_key(account_id, chat_id);
        let previous = self.store.clone();
        let telegram = &mut self.store.telegram;
        match mode {
            TelegramChatAiMode::Off => {
                if !telegram.off_chats.contains(&key)
                    && telegram.off_chats.len() >= MAX_TELEGRAM_OFF_CHATS
                {
                    return Err("too many chats are turned off for AI".to_owned());
                }
                telegram.chats.remove(&key);
                telegram.auto_chats.remove(&key);
                telegram.off_chats.insert(key);
            }
            TelegramChatAiMode::Suggest | TelegramChatAiMode::Auto => {
                telegram.off_chats.remove(&key);
                if !telegram.chats.contains(&key) && telegram.chats.len() >= MAX_TELEGRAM_AI_CHATS {
                    return Err("too many chats are allowed for AI access".to_owned());
                }
                telegram.chats.insert(key.clone());
                if mode == TelegramChatAiMode::Auto {
                    telegram.auto_chats.insert(key);
                } else {
                    telegram.auto_chats.remove(&key);
                }
            }
        }
        self.persist().inspect_err(|_| self.store = previous)
    }

    pub(crate) fn set_decisions(&mut self, settings: DecisionSettings) -> Result<(), String> {
        let settings = settings.validated()?;
        let previous = self.store.clone();
        self.store.telegram.decisions = settings;
        self.persist().inspect_err(|_| self.store = previous)
    }

    pub(crate) fn set_auto_reply(&mut self, mut settings: AutoReplySettings) -> Result<(), String> {
        settings.custom_prompt = settings.custom_prompt.replace("\r\n", "\n").trim().to_owned();
        if settings.custom_prompt.chars().count() > MAX_CUSTOM_PROMPT_CHARS {
            return Err(format!(
                "the extra instructions must be at most {MAX_CUSTOM_PROMPT_CHARS} characters"
            ));
        }
        if settings
            .custom_prompt
            .chars()
            .any(|character| character.is_control() && character != '\n')
        {
            return Err("the extra instructions contain control characters".to_owned());
        }
        if !(AUTO_REPLY_MIN_DELAY_SECONDS..=AUTO_REPLY_MAX_DELAY_SECONDS)
            .contains(&settings.delay_seconds)
        {
            return Err(format!(
                "the reply delay must be between {AUTO_REPLY_MIN_DELAY_SECONDS} and {AUTO_REPLY_MAX_DELAY_SECONDS} seconds"
            ));
        }
        let previous = self.store.clone();
        self.store.telegram.auto_reply = settings;
        self.persist().inspect_err(|_| self.store = previous)
    }

    /// Replaces the assistant's memory; rolled back if it cannot be saved.
    pub(crate) fn set_assistant_memory(
        &mut self,
        memory: crate::assistant::memory::AssistantMemory,
    ) -> Result<(), String> {
        let previous = self.store.clone();
        self.store.assistant = memory;
        self.persist().inspect_err(|_| self.store = previous)
    }

    pub(crate) fn set_answers(
        &mut self,
        entries: Vec<crate::ai_answers::AnswerEntry>,
    ) -> Result<(), String> {
        let entries = crate::ai_answers::validate_answers(entries)?;
        let previous = self.store.clone();
        self.store.answers = entries;
        self.persist().inspect_err(|_| self.store = previous)
    }
}

pub(crate) fn map_ai_store_error(error: AiProviderError) -> String {
    crate::map_ai_error(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(preset_id: &str) -> AiConnectionInput {
        AiConnectionInput {
            label: " Groq personal ".to_owned(),
            preset_id: preset_id.to_owned(),
            endpoint: "https://evil.example/v1".to_owned(),
            model: " llama-3.3-70b-versatile ".to_owned(),
            enabled: true,
            max_concurrent: 1,
        }
    }

    #[test]
    fn fixed_presets_ignore_the_submitted_endpoint() {
        let (preset, normalized) = normalize_input(&input("groq")).unwrap();
        assert_eq!(preset.id, "groq");
        assert_eq!(normalized.endpoint, "https://api.groq.com/openai/v1");
        assert_eq!(normalized.label, "Groq personal");
        assert_eq!(normalized.model, "llama-3.3-70b-versatile");
    }

    #[test]
    fn editable_presets_require_a_usable_endpoint() {
        let mut custom = input("custom");
        assert_eq!(normalize_input(&custom).unwrap().1.endpoint, "https://evil.example/v1");
        custom.endpoint = String::new();
        assert!(normalize_input(&custom).is_err());
        let mut cloudflare = input("cloudflare");
        cloudflare.endpoint = String::new();
        assert!(normalize_input(&cloudflare).unwrap_err().contains("ACCOUNT_ID"));
        let mut ollama = input("ollama");
        ollama.endpoint = String::new();
        assert_eq!(normalize_input(&ollama).unwrap().1.endpoint, "http://127.0.0.1:11434");
    }

    #[test]
    fn invalid_input_is_rejected() {
        assert!(normalize_input(&input("unknown")).is_err());
        let mut empty = input("groq");
        empty.model = "  ".to_owned();
        assert!(normalize_input(&empty).is_err());
        let mut control = input("groq");
        control.label = "a\nb".to_owned();
        assert!(normalize_input(&control).is_err());
        for parallel in [0, 9] {
            let mut capacity = input("groq");
            capacity.max_concurrent = parallel;
            assert!(normalize_input(&capacity).is_err());
        }
        let mut eight = input("groq");
        eight.max_concurrent = 8;
        assert_eq!(normalize_input(&eight).unwrap().1.max_concurrent, 8);
    }

    #[test]
    fn store_round_trips_and_drops_unknown_presets() {
        let directory =
            std::env::temp_dir().join(format!("walle-ai-{}", new_connection_id().unwrap()));
        let path = directory.join("ai-connections.json");
        let mut store = AiStoreFile::default();
        store.connections.push(AiConnection {
            id: "ai-1".to_owned(),
            label: "Groq".to_owned(),
            preset_id: "groq".to_owned(),
            endpoint: "https://api.groq.com/openai/v1".to_owned(),
            model: "m".to_owned(),
            enabled: true,
            max_concurrent: 3,
        });
        store
            .connections
            .push(AiConnection { preset_id: "removed".to_owned(), ..store.connections[0].clone() });
        store.telegram.enabled = true;
        store.telegram.chats.insert(TelegramAiAccess::chat_key("acc", "42"));
        save_store(&path, &store).unwrap();
        let loaded = load_store(&path);
        assert_eq!(loaded.connections.len(), 1);
        assert_eq!(loaded.connections[0].max_concurrent, 3);
        assert!(loaded.telegram.allows("acc", "42"));
        assert!(!loaded.telegram.allows("acc", "43"));
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn automatic_replies_need_every_switch() {
        let mut access = TelegramAiAccess { enabled: true, ..TelegramAiAccess::default() };
        let key = TelegramAiAccess::chat_key("acc", "42");
        access.chats.insert(key.clone());
        access.auto_chats.insert(key);
        assert_eq!(access.mode("acc", "42"), TelegramChatAiMode::Auto);
        assert!(!access.allows_auto_reply("acc", "42"), "auto reply switch is off");
        access.auto_reply.enabled = true;
        assert!(access.allows_auto_reply("acc", "42"));
        access.enabled = false;
        assert!(!access.allows_auto_reply("acc", "42"), "global AI access is off");
        assert_eq!(access.mode("acc", "43"), TelegramChatAiMode::Off);
    }

    #[test]
    fn reply_to_everyone_covers_only_unchosen_one_to_one_chats() {
        let mut access = TelegramAiAccess { enabled: true, ..TelegramAiAccess::default() };
        access.auto_reply.enabled = true;
        assert!(!access.allows_unset_chat_auto_reply("acc", "42"), "switch is off by default");
        access.auto_reply.everyone = true;
        assert!(access.allows_unset_chat_auto_reply("acc", "42"));
        assert!(!access.allows_unset_chat_auto_reply("acc", "-100500"), "groups and channels");
        assert!(!access.allows_unset_chat_auto_reply("acc", "abc"));
        access.off_chats.insert(TelegramAiAccess::chat_key("acc", "43"));
        assert!(!access.allows_unset_chat_auto_reply("acc", "43"), "explicitly Off");
        access.chats.insert(TelegramAiAccess::chat_key("acc", "44"));
        assert!(!access.allows_unset_chat_auto_reply("acc", "44"), "explicitly Suggest");
        access.auto_reply.enabled = false;
        assert!(!access.allows_unset_chat_auto_reply("acc", "42"), "auto replies are off");
        access.auto_reply.enabled = true;
        access.enabled = false;
        assert!(!access.allows_unset_chat_auto_reply("acc", "42"), "global AI access is off");
    }

    #[test]
    fn decision_settings_are_validated() {
        let base = DecisionSettings {
            enabled: true,
            targets: vec![" me ".to_owned(), "@obiljon_dev".to_owned(), String::new()],
            ..DecisionSettings::default()
        };
        let valid = base.clone().validated().unwrap();
        assert_eq!(valid.targets, vec!["me", "@obiljon_dev"]);

        let mut three = base.clone();
        three.targets.push("12345".to_owned());
        assert!(three.validated().is_err());

        let mut bad = base.clone();
        bad.targets = vec!["https://t.me/x".to_owned()];
        assert!(bad.validated().is_err());

        let mut none = base.clone();
        none.targets.clear();
        assert!(none.validated().is_err(), "enabled without anyone to notify");

        let mut multiline = base.clone();
        multiline.holding_message = "a\nb".to_owned();
        assert!(multiline.validated().is_err());

        let mut language = base;
        language.language = "de".to_owned();
        assert_eq!(language.validated().unwrap().language, "uz");
    }

    #[test]
    fn older_connections_run_one_request_at_a_time() {
        let connection: AiConnection = serde_json::from_str(
            r#"{"id":"ai-1","label":"Groq","preset_id":"groq","endpoint":"https://api.groq.com/openai/v1","model":"m","enabled":true}"#,
        )
        .unwrap();
        assert_eq!(connection.max_concurrent, 1);
        let input: AiConnectionInput = serde_json::from_str(
            r#"{"label":"Groq","preset_id":"groq","model":"m","enabled":true}"#,
        )
        .unwrap();
        assert_eq!(input.max_concurrent, 1);
    }

    #[test]
    fn older_settings_files_get_safe_auto_reply_defaults() {
        let access: TelegramAiAccess =
            serde_json::from_str(r#"{"enabled":true,"chats":["acc:42"]}"#).unwrap();
        assert!(!access.auto_reply.enabled);
        assert!(access.auto_reply.marker);
        assert_eq!(access.auto_reply.delay_seconds, AUTO_REPLY_DEFAULT_DELAY_SECONDS);
        assert!(access.auto_chats.is_empty());
        assert!(!access.auto_reply.everyone);
        assert!(access.off_chats.is_empty());
    }

    #[test]
    fn telegram_access_needs_both_the_global_switch_and_the_chat() {
        let mut access = TelegramAiAccess::default();
        access.chats.insert(TelegramAiAccess::chat_key("acc", "42"));
        assert!(!access.allows("acc", "42"));
        access.enabled = true;
        assert!(access.allows("acc", "42"));
        assert!(!access.allows("other", "42"));
    }

    #[test]
    fn missing_or_corrupt_store_files_start_empty() {
        let directory =
            std::env::temp_dir().join(format!("walle-ai-{}", new_connection_id().unwrap()));
        let path = directory.join("ai-connections.json");
        assert_eq!(load_store(&path).connections.len(), 0);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(load_store(&path).connections.len(), 0);
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn rate_limits_and_key_errors_map_to_distinct_health_states() {
        assert_eq!(
            health_from_error(
                &AiProviderError::RateLimited { retry_after_seconds: None },
                String::new(),
                1
            )
            .state,
            AiHealthState::RateLimited
        );
        assert_eq!(
            health_from_error(&AiProviderError::Unauthorized, String::new(), 1).state,
            AiHealthState::KeyRejected
        );
        assert_eq!(
            health_from_error(&AiProviderError::Network, String::new(), 1).state,
            AiHealthState::Unreachable
        );
    }
}
