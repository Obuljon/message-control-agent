use std::fmt;

use zeroize::Zeroize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialKey(String);

impl CredentialKey {
    pub fn new(value: impl Into<String>) -> Result<Self, CredentialError> {
        let value = value.into();
        if value.is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
            return Err(CredentialError::InvalidKey);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    pub fn new(value: impl Into<String>) -> Result<Self, CredentialError> {
        let value = value.into();
        if value.is_empty() || value.chars().any(char::is_control) {
            return Err(CredentialError::InvalidSecret);
        }
        Ok(Self(value))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretValue(REDACTED)")
    }
}

impl Drop for SecretValue {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Debug, thiserror::Error, Clone, Copy, PartialEq, Eq)]
pub enum CredentialError {
    #[error("credential key is invalid")]
    InvalidKey,
    #[error("credential value is invalid")]
    InvalidSecret,
    #[error("credential does not exist")]
    NotFound,
    #[error("secure credential storage is unavailable")]
    Unavailable,
    #[error("credential already exists")]
    AlreadyExists,
    #[error("secure credential operation failed")]
    OperationFailed,
}

pub trait CredentialStore: Send + Sync {
    fn create(&self, key: &CredentialKey, value: &SecretValue) -> Result<(), CredentialError>;
    fn retrieve(&self, key: &CredentialKey) -> Result<SecretValue, CredentialError>;
    fn replace(&self, key: &CredentialKey, value: &SecretValue) -> Result<(), CredentialError>;
    fn delete(&self, key: &CredentialKey) -> Result<(), CredentialError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_debug_output_is_redacted() {
        let secret = SecretValue::new("synthetic-token").unwrap();
        assert_eq!(format!("{secret:?}"), "SecretValue(REDACTED)");
        assert!(!format!("{secret:?}").contains("synthetic-token"));
    }

    #[test]
    fn keys_and_secrets_reject_controls() {
        assert_eq!(CredentialKey::new("bad\nkey"), Err(CredentialError::InvalidKey));
        assert_eq!(SecretValue::new("bad\nsecret"), Err(CredentialError::InvalidSecret));
    }
}
