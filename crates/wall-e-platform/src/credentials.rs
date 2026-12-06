use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use keyring::{Entry, Error as KeyringError};
use wall_e_core::{CredentialError, CredentialKey, CredentialStore, SecretValue};

const SERVICE_NAME: &str = "org.walle.desktop";

/// Native credential storage selected by the keyring ecosystem for the target OS.
pub struct OsCredentialStore;

impl OsCredentialStore {
    fn entry(key: &CredentialKey) -> Result<Entry, CredentialError> {
        Entry::new(SERVICE_NAME, key.as_str()).map_err(map_keyring_error)
    }

    /// Performs a read-only keyring availability check without creating or
    /// modifying a credential.
    pub fn probe() -> Result<(), CredentialError> {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| CredentialError::OperationFailed)?
            .as_nanos();
        let key = CredentialKey::new(format!("readiness:probe:{}:{timestamp}", std::process::id()))
            .map_err(|_| CredentialError::OperationFailed)?;
        match Self::entry(&key)?.get_password() {
            Ok(_) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(map_keyring_error(error)),
        }
    }
}

impl CredentialStore for OsCredentialStore {
    fn create(&self, key: &CredentialKey, value: &SecretValue) -> Result<(), CredentialError> {
        let entry = Self::entry(key)?;
        match entry.get_password() {
            Ok(_) => Err(CredentialError::AlreadyExists),
            Err(KeyringError::NoEntry) => {
                entry.set_password(value.expose()).map_err(map_keyring_error)
            }
            Err(error) => Err(map_keyring_error(error)),
        }
    }

    fn retrieve(&self, key: &CredentialKey) -> Result<SecretValue, CredentialError> {
        let value = Self::entry(key)?.get_password().map_err(map_keyring_error)?;
        SecretValue::new(value).map_err(|_| CredentialError::OperationFailed)
    }

    fn replace(&self, key: &CredentialKey, value: &SecretValue) -> Result<(), CredentialError> {
        Self::entry(key)?.set_password(value.expose()).map_err(map_keyring_error)
    }

    fn delete(&self, key: &CredentialKey) -> Result<(), CredentialError> {
        match Self::entry(key)?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(map_keyring_error(error)),
        }
    }
}

fn map_keyring_error(error: KeyringError) -> CredentialError {
    match error {
        KeyringError::NoEntry => CredentialError::NotFound,
        KeyringError::NoStorageAccess(_)
        | KeyringError::NoDefaultStore
        | KeyringError::NotSupportedByStore(_) => CredentialError::Unavailable,
        KeyringError::Invalid(_, _) | KeyringError::TooLong(_, _) => CredentialError::InvalidSecret,
        _ => CredentialError::OperationFailed,
    }
}

#[derive(Clone)]
pub struct MockCredentialStore {
    state: Arc<Mutex<MockState>>,
}

impl Default for MockCredentialStore {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Default)]
struct MockState {
    available: bool,
    values: HashMap<String, String>,
}

impl MockCredentialStore {
    pub fn new() -> Self {
        Self { state: Arc::new(Mutex::new(MockState { available: true, values: HashMap::new() })) }
    }

    pub fn unavailable() -> Self {
        Self { state: Arc::new(Mutex::new(MockState { available: false, values: HashMap::new() })) }
    }

    fn with_state<T>(
        &self,
        operation: impl FnOnce(&mut MockState) -> Result<T, CredentialError>,
    ) -> Result<T, CredentialError> {
        let mut state = self.state.lock().map_err(|_| CredentialError::OperationFailed)?;
        if !state.available {
            return Err(CredentialError::Unavailable);
        }
        operation(&mut state)
    }
}

impl CredentialStore for MockCredentialStore {
    fn create(&self, key: &CredentialKey, value: &SecretValue) -> Result<(), CredentialError> {
        self.with_state(|state| {
            if state.values.contains_key(key.as_str()) {
                return Err(CredentialError::AlreadyExists);
            }
            state.values.insert(key.as_str().to_owned(), value.expose().to_owned());
            Ok(())
        })
    }

    fn retrieve(&self, key: &CredentialKey) -> Result<SecretValue, CredentialError> {
        self.with_state(|state| {
            state.values.get(key.as_str()).cloned().ok_or(CredentialError::NotFound).and_then(
                |value| SecretValue::new(value).map_err(|_| CredentialError::OperationFailed),
            )
        })
    }

    fn replace(&self, key: &CredentialKey, value: &SecretValue) -> Result<(), CredentialError> {
        self.with_state(|state| {
            if !state.values.contains_key(key.as_str()) {
                return Err(CredentialError::NotFound);
            }
            state.values.insert(key.as_str().to_owned(), value.expose().to_owned());
            Ok(())
        })
    }

    fn delete(&self, key: &CredentialKey) -> Result<(), CredentialError> {
        self.with_state(|state| {
            state.values.remove(key.as_str());
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_key() -> CredentialKey {
        CredentialKey::new("test:max:account-1").unwrap()
    }

    #[test]
    fn mock_store_supports_lifecycle_without_plaintext_files() {
        let store = MockCredentialStore::new();
        let key = fixture_key();
        let first = SecretValue::new("synthetic-token").unwrap();
        let replacement = SecretValue::new("replacement-token").unwrap();

        store.create(&key, &first).unwrap();
        assert_eq!(store.create(&key, &first), Err(CredentialError::AlreadyExists));
        assert_eq!(store.retrieve(&key).unwrap().expose(), "synthetic-token");
        store.replace(&key, &replacement).unwrap();
        assert_eq!(store.retrieve(&key).unwrap().expose(), "replacement-token");
        store.delete(&key).unwrap();
        store.delete(&key).unwrap();
        assert_eq!(store.retrieve(&key), Err(CredentialError::NotFound));
    }

    #[test]
    fn unavailable_store_fails_closed() {
        let store = MockCredentialStore::unavailable();
        let key = fixture_key();
        let value = SecretValue::new("synthetic-token").unwrap();

        assert_eq!(store.create(&key, &value), Err(CredentialError::Unavailable));
        assert_eq!(store.retrieve(&key), Err(CredentialError::Unavailable));
    }
}
