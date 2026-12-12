//! Built-in AI provider presets. Every preset speaks the OpenAI Chat
//! Completions format (or Ollama's native API), so one HTTP client serves all
//! of them; only the base URL, key and model differ. Free-tier limits change
//! often and are therefore not encoded here: rate limits are learned from the
//! provider's 429 responses at run time.

use serde::Serialize;

use crate::ProviderKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PricingTier {
    /// A permanent free tier exists (limits apply).
    Free,
    /// Free trial credits or a limited free plan.
    FreeTrial,
    /// Paid usage only.
    Paid,
    /// Runs locally on this computer.
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ProviderPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: ProviderKind,
    /// Default base URL. Empty for presets where the user must enter one.
    pub base_url: &'static str,
    /// Absolute URL that lists models, when it is not `{base_url}/models`.
    pub models_url: Option<&'static str>,
    /// Where the user creates an API key.
    pub key_url: &'static str,
    pub requires_api_key: bool,
    /// The user may (or, when `base_url` is empty, must) edit the endpoint.
    pub endpoint_editable: bool,
    pub pricing: PricingTier,
    /// Free-tier requests may be used by the provider to improve its products.
    pub free_tier_data_use_warning: bool,
    /// A suggested model ID; the model list loaded from the provider wins.
    pub suggested_model: &'static str,
    /// Set when the provider shut the service down. A retired preset is kept
    /// only so existing connections stay visible and can be deleted (with
    /// their vault key); it cannot be added, edited or used.
    pub retired: Option<&'static str>,
}

const fn preset(
    id: &'static str,
    name: &'static str,
    base_url: &'static str,
    key_url: &'static str,
    pricing: PricingTier,
    suggested_model: &'static str,
) -> ProviderPreset {
    ProviderPreset {
        id,
        name,
        kind: ProviderKind::OpenAiCompatible,
        base_url,
        models_url: None,
        key_url,
        requires_api_key: true,
        endpoint_editable: false,
        pricing,
        free_tier_data_use_warning: false,
        suggested_model,
        retired: None,
    }
}

pub const PROVIDER_PRESETS: &[ProviderPreset] = &[
    preset(
        "groq",
        "Groq",
        "https://api.groq.com/openai/v1",
        "https://console.groq.com/keys",
        PricingTier::Free,
        "llama-3.3-70b-versatile",
    ),
    ProviderPreset {
        free_tier_data_use_warning: true,
        ..preset(
            "gemini",
            "Google Gemini",
            "https://generativelanguage.googleapis.com/v1beta/openai",
            "https://aistudio.google.com/apikey",
            PricingTier::Free,
            "gemini-3.5-flash-lite",
        )
    },
    ProviderPreset {
        free_tier_data_use_warning: true,
        ..preset(
            "openrouter",
            "OpenRouter",
            "https://openrouter.ai/api/v1",
            "https://openrouter.ai/settings/keys",
            PricingTier::Free,
            "openrouter/auto",
        )
    },
    ProviderPreset {
        free_tier_data_use_warning: true,
        ..preset(
            "mistral",
            "Mistral AI",
            "https://api.mistral.ai/v1",
            "https://console.mistral.ai/api-keys",
            PricingTier::Free,
            "mistral-small-latest",
        )
    },
    preset(
        "cerebras",
        "Cerebras",
        "https://api.cerebras.ai/v1",
        "https://cloud.cerebras.ai/platform",
        PricingTier::Free,
        "llama-3.3-70b",
    ),
    ProviderPreset {
        models_url: Some("https://models.github.ai/catalog/models"),
        retired: Some(
            "GitHub retired GitHub Models on 2026-07-30 and its API no longer answers; delete this connection and use another provider",
        ),
        ..preset(
            "github",
            "GitHub Models",
            "https://models.github.ai/inference",
            "https://github.com/settings/personal-access-tokens",
            PricingTier::Free,
            "openai/gpt-4.1-mini",
        )
    },
    preset(
        "nvidia",
        "NVIDIA NIM",
        "https://integrate.api.nvidia.com/v1",
        "https://build.nvidia.com/settings/api-keys",
        PricingTier::Free,
        "meta/llama-3.3-70b-instruct",
    ),
    preset(
        "sambanova",
        "SambaNova",
        "https://api.sambanova.ai/v1",
        "https://cloud.sambanova.ai/apis",
        PricingTier::Free,
        "Meta-Llama-3.3-70B-Instruct",
    ),
    preset(
        "huggingface",
        "Hugging Face",
        "https://router.huggingface.co/v1",
        "https://huggingface.co/settings/tokens",
        PricingTier::FreeTrial,
        "openai/gpt-oss-120b",
    ),
    ProviderPreset {
        endpoint_editable: true,
        ..preset(
            "cloudflare",
            "Cloudflare Workers AI",
            "https://api.cloudflare.com/client/v4/accounts/ACCOUNT_ID/ai/v1",
            "https://dash.cloudflare.com/profile/api-tokens",
            PricingTier::Free,
            "@cf/meta/llama-3.3-70b-instruct-fp8-fast",
        )
    },
    preset(
        "cohere",
        "Cohere",
        "https://api.cohere.ai/compatibility/v1",
        "https://dashboard.cohere.com/api-keys",
        PricingTier::FreeTrial,
        "command-r-plus",
    ),
    preset(
        "openai",
        "OpenAI",
        "https://api.openai.com/v1",
        "https://platform.openai.com/api-keys",
        PricingTier::Paid,
        "gpt-4.1-mini",
    ),
    preset(
        "anthropic",
        "Anthropic Claude",
        "https://api.anthropic.com/v1",
        "https://console.anthropic.com/settings/keys",
        PricingTier::Paid,
        "claude-sonnet-4-5",
    ),
    preset(
        "deepseek",
        "DeepSeek",
        "https://api.deepseek.com/v1",
        "https://platform.deepseek.com/api_keys",
        PricingTier::Paid,
        "deepseek-chat",
    ),
    preset("xai", "xAI Grok", "https://api.x.ai/v1", "https://console.x.ai", PricingTier::Paid, ""),
    preset(
        "together",
        "Together AI",
        "https://api.together.xyz/v1",
        "https://api.together.ai/settings/api-keys",
        PricingTier::Paid,
        "",
    ),
    ProviderPreset {
        kind: ProviderKind::Ollama,
        requires_api_key: false,
        endpoint_editable: true,
        ..preset(
            "ollama",
            "Ollama (local)",
            "http://127.0.0.1:11434",
            "https://ollama.com/download",
            PricingTier::Local,
            "llama3.2",
        )
    },
    ProviderPreset {
        endpoint_editable: true,
        ..preset("custom", "Custom OpenAI-compatible", "", "", PricingTier::Paid, "")
    },
];

pub fn provider_preset(id: &str) -> Option<&'static ProviderPreset> {
    PROVIDER_PRESETS.iter().find(|preset| preset.id == id)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn preset_ids_are_unique_and_endpoints_are_secure() {
        let mut ids = BTreeSet::new();
        for preset in PROVIDER_PRESETS {
            assert!(ids.insert(preset.id), "duplicate preset {}", preset.id);
            assert!(
                preset.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
                "{}",
                preset.id
            );
            if preset.base_url.is_empty() {
                assert!(preset.endpoint_editable, "{} needs an editable endpoint", preset.id);
            } else if preset.pricing == PricingTier::Local {
                assert!(preset.base_url.starts_with("http://127.0.0.1"));
            } else {
                assert!(preset.base_url.starts_with("https://"), "{}", preset.id);
            }
            if preset.requires_api_key && preset.id != "custom" {
                assert!(preset.key_url.starts_with("https://"), "{}", preset.id);
            }
        }
    }

    #[test]
    fn presets_are_found_by_id() {
        assert_eq!(provider_preset("groq").map(|preset| preset.name), Some("Groq"));
        assert_eq!(provider_preset("ollama").map(|preset| preset.kind), Some(ProviderKind::Ollama));
        assert!(provider_preset("unknown").is_none());
    }

    #[test]
    fn github_models_is_marked_retired() {
        assert!(provider_preset("github").is_some_and(|preset| preset.retired.is_some()));
        assert!(provider_preset("groq").is_some_and(|preset| preset.retired.is_none()));
    }
}
