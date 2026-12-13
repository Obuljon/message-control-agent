#[cfg(not(test))]
use std::env;
#[cfg(debug_assertions)]
use std::path::PathBuf;

use wall_e_core::SecretValue;

#[derive(Clone)]
pub(crate) struct TelegramApplicationConfig {
    pub(crate) api_id: i32,
    pub(crate) api_hash: SecretValue,
}

#[cfg_attr(test, allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TelegramApplicationConfigError {
    MissingApiId,
    MissingApiHash,
    InvalidApiId,
    InvalidApiHash,
}

impl TelegramApplicationConfig {
    /// Loads application-owned values from the development environment.
    ///
    /// In debug builds the repository-root `.env` is loaded to match the
    /// development startup contract. Release builds never load a local `.env`.
    /// Values are kept inside Rust and are never returned through IPC.
    pub(crate) fn load() -> Result<Self, TelegramApplicationConfigError> {
        #[cfg(test)]
        {
            Self::from_values("12345", "synthetic-api-hash")
        }

        #[cfg(not(test))]
        {
            load_local_development_env();
            // Process variables win; a packaged build falls back to the
            // values compiled in by the release script (ADR-0033).
            let api_id = env::var("WALLE_TELEGRAM_API_ID")
                .or_else(|_| env::var("TG_API_ID"))
                .ok()
                .or_else(|| option_env!("WALLE_BUILD_TELEGRAM_API_ID").map(str::to_owned))
                .ok_or(TelegramApplicationConfigError::MissingApiId)?;
            let api_hash = env::var("WALLE_TELEGRAM_API_HASH")
                .or_else(|_| env::var("TG_API_HASH"))
                .ok()
                .or_else(|| option_env!("WALLE_BUILD_TELEGRAM_API_HASH").map(str::to_owned))
                .ok_or(TelegramApplicationConfigError::MissingApiHash)?;
            Self::from_values(&api_id, &api_hash)
        }
    }

    pub(crate) fn from_values(
        api_id: &str,
        api_hash: &str,
    ) -> Result<Self, TelegramApplicationConfigError> {
        let api_id = api_id
            .trim()
            .parse::<i32>()
            .map_err(|_| TelegramApplicationConfigError::InvalidApiId)?;
        if api_id <= 0 {
            return Err(TelegramApplicationConfigError::InvalidApiId);
        }
        let api_hash = api_hash.trim();
        if api_hash.is_empty() || api_hash.chars().count() > 256 {
            return Err(TelegramApplicationConfigError::InvalidApiHash);
        }
        let api_hash = SecretValue::new(api_hash.to_owned())
            .map_err(|_| TelegramApplicationConfigError::InvalidApiHash)?;
        Ok(Self { api_id, api_hash })
    }
}

/// Loads only the local development environment. Existing process variables
/// remain authoritative, and failures are intentionally ignored so missing
/// configuration continues to fail closed through the typed config loader.
pub(crate) fn load_local_development_env() {
    #[cfg(debug_assertions)]
    {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../.env");
        let _ = dotenvy::from_path(path);
    }
}
