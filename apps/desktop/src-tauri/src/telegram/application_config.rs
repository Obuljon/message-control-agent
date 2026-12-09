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
    /// Loads application-owned values provisioned at build time.
    ///
    /// These values are intentionally not user configuration. Release builds
    /// may embed them in the binary, so distribution documentation must never
    /// describe them as confidential from an end user.
    pub(crate) fn load() -> Result<Self, TelegramApplicationConfigError> {
        #[cfg(test)]
        {
            Self::from_values("12345", "synthetic-api-hash")
        }

        #[cfg(not(test))]
        {
            let api_id = option_env!("WALLE_TELEGRAM_API_ID")
                .ok_or(TelegramApplicationConfigError::MissingApiId)?;
            let api_hash = option_env!("WALLE_TELEGRAM_API_HASH")
                .ok_or(TelegramApplicationConfigError::MissingApiHash)?;
            Self::from_values(api_id, api_hash)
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
