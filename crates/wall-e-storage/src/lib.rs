use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use getrandom::fill as fill_random;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{SqlitePool, migrate::MigrateError};
use thiserror::Error;
use wall_e_core::{CredentialError, CredentialKey, CredentialStore, SecretValue};
use zeroize::Zeroize;

mod repositories;

pub use repositories::{
    CachedMessageMedia, SqliteRepositories, StoredAuditEvent, StoredCheckInRound, StoredMission,
};

const DATABASE_KEY_PREFIX: &str = "walle:database:";
const DATABASE_KEY_BYTES: usize = 32;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("SQLite connection failed")]
    Connection(#[source] sqlx::Error),

    #[error("SQLite migration failed")]
    Migration(#[source] MigrateError),

    #[error("encrypted storage is required for file-backed databases")]
    EncryptionRequired,

    #[error("database path is invalid")]
    InvalidDatabasePath,

    #[error("database path operation failed")]
    Path(#[source] std::io::Error),

    #[error("secure database key storage is unavailable")]
    CredentialStoreUnavailable,

    #[error("database encryption key is missing")]
    MissingDatabaseKey,

    #[error("secure database key operation failed")]
    CredentialOperation(#[source] CredentialError),

    #[error("secure random database-key generation failed")]
    Random,

    #[error("the linked SQLite implementation does not provide SQLCipher")]
    EncryptionUnavailable,

    #[error("encrypted database integrity verification failed: {0}")]
    IntegrityCheckFailed(String),

    #[error("database key rotation failed")]
    KeyRotation,

    #[error("encrypted backup destination already exists")]
    BackupDestinationExists,

    #[error("encrypted backup failed")]
    Backup(#[source] std::io::Error),
}

#[derive(Clone)]
struct DatabaseKeyManager {
    store: Arc<dyn CredentialStore>,
    key: CredentialKey,
}

impl DatabaseKeyManager {
    fn new(
        store: Arc<dyn CredentialStore>,
        database_id: impl AsRef<str>,
    ) -> Result<Self, StorageError> {
        let database_id = database_id.as_ref();
        if database_id.is_empty()
            || database_id.len() > 128
            || database_id.chars().any(char::is_control)
        {
            return Err(StorageError::InvalidDatabasePath);
        }
        let key = CredentialKey::new(format!("{DATABASE_KEY_PREFIX}{database_id}"))
            .map_err(StorageError::CredentialOperation)?;
        Ok(Self { store, key })
    }

    fn load_or_create(&self, database_exists: bool) -> Result<SecretValue, StorageError> {
        match self.store.retrieve(&self.key) {
            Ok(value) => Ok(value),
            Err(CredentialError::NotFound) if database_exists => {
                Err(StorageError::MissingDatabaseKey)
            }
            Err(CredentialError::NotFound) => {
                let mut bytes = [0_u8; DATABASE_KEY_BYTES];
                fill_random(&mut bytes).map_err(|_| StorageError::Random)?;
                let value = SecretValue::new(hex::encode(bytes))
                    .map_err(StorageError::CredentialOperation)?;
                bytes.zeroize();
                match self.store.create(&self.key, &value) {
                    Ok(()) => Ok(value),
                    Err(CredentialError::AlreadyExists) => {
                        self.store.retrieve(&self.key).map_err(map_credential_error)
                    }
                    Err(error) => Err(map_credential_error(error)),
                }
            }
            Err(error) => Err(map_credential_error(error)),
        }
    }

    fn replace(&self, value: &SecretValue) -> Result<(), StorageError> {
        self.store.replace(&self.key, value).map_err(map_credential_error)
    }

    fn delete(&self) -> Result<(), StorageError> {
        self.store.delete(&self.key).map_err(map_credential_error)
    }
}

fn map_credential_error(error: CredentialError) -> StorageError {
    match error {
        CredentialError::NotFound => StorageError::MissingDatabaseKey,
        CredentialError::Unavailable => StorageError::CredentialStoreUnavailable,
        other => StorageError::CredentialOperation(other),
    }
}

#[derive(Clone)]
pub struct SqliteStore {
    pool: SqlitePool,
    database_path: Option<PathBuf>,
    key_manager: Option<DatabaseKeyManager>,
}

impl SqliteStore {
    /// File-backed plaintext storage is intentionally unavailable.
    pub async fn connect(_path: impl AsRef<Path>) -> Result<Self, StorageError> {
        Err(StorageError::EncryptionRequired)
    }

    /// Opens a database using SQLCipher and a key held by the injected vault.
    pub async fn connect_encrypted(
        path: impl AsRef<Path>,
        credential_store: Arc<dyn CredentialStore>,
        database_id: impl AsRef<str>,
    ) -> Result<Self, StorageError> {
        let path = path.as_ref().to_owned();
        prepare_database_path(&path)?;
        let database_exists = match fs::symlink_metadata(&path) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
                    return Err(StorageError::InvalidDatabasePath);
                }
                true
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => return Err(StorageError::Path(error)),
        };
        let key_manager = DatabaseKeyManager::new(credential_store, database_id)?;
        let key = key_manager.load_or_create(database_exists)?;
        let options = encrypted_options(&path, &key);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(StorageError::Connection)?;
        let store = Self { pool, database_path: Some(path), key_manager: Some(key_manager) };
        verify_sqlcipher(&store.pool, false).await?;
        store.run_migrations().await?;
        verify_sqlcipher(&store.pool, true).await?;
        Ok(store)
    }

    /// Creates an in-memory store for synthetic tests only. It never persists data.
    pub async fn connect_in_memory() -> Result<Self, StorageError> {
        let options = SqliteConnectOptions::new()
            .filename(":memory:")
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(StorageError::Connection)?;
        let store = Self { pool, database_path: None, key_manager: None };
        store.run_migrations().await?;
        Ok(store)
    }

    /// Verifies the linked SQLCipher implementation without touching disk.
    pub async fn probe_encryption() -> Result<String, StorageError> {
        let mut bytes = [0_u8; DATABASE_KEY_BYTES];
        fill_random(&mut bytes).map_err(|_| StorageError::Random)?;
        let key =
            SecretValue::new(hex::encode(bytes)).map_err(StorageError::CredentialOperation)?;
        bytes.zeroize();
        let options = encrypted_options(Path::new(":memory:"), &key);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(StorageError::Connection)?;
        sqlx::query("CREATE TABLE encrypted_probe(value TEXT NOT NULL)")
            .execute(&pool)
            .await
            .map_err(StorageError::Connection)?;
        let version = verify_sqlcipher(&pool, true).await?;
        pool.close().await;
        Ok(version)
    }

    async fn run_migrations(&self) -> Result<(), StorageError> {
        sqlx::migrate!("./migrations").run(&self.pool).await.map_err(StorageError::Migration)
    }

    pub fn repositories(&self) -> SqliteRepositories {
        SqliteRepositories::new(self.pool.clone())
    }

    pub async fn inbound_event_count(&self) -> Result<i64, wall_e_core::PortError> {
        sqlx::query_scalar("SELECT COUNT(*) FROM inbound_events")
            .fetch_one(&self.pool)
            .await
            .map_err(|_| wall_e_core::PortError::Internal)
    }

    pub async fn message_count(&self) -> Result<i64, wall_e_core::PortError> {
        sqlx::query_scalar("SELECT COUNT(*) FROM messages")
            .fetch_one(&self.pool)
            .await
            .map_err(|_| wall_e_core::PortError::Internal)
    }

    pub async fn encryption_version(&self) -> Result<String, StorageError> {
        verify_sqlcipher(&self.pool, true).await
    }

    /// Re-encrypts the database and updates the vault key with rollback on vault failure.
    pub async fn rotate_key(&self) -> Result<(), StorageError> {
        let key_manager = self.key_manager.as_ref().ok_or(StorageError::EncryptionRequired)?;
        let current = key_manager.store.retrieve(&key_manager.key).map_err(map_credential_error)?;
        let mut bytes = [0_u8; DATABASE_KEY_BYTES];
        fill_random(&mut bytes).map_err(|_| StorageError::Random)?;
        let replacement =
            SecretValue::new(hex::encode(bytes)).map_err(StorageError::CredentialOperation)?;
        bytes.zeroize();

        rekey(&self.pool, &replacement).await?;
        if key_manager.replace(&replacement).is_ok() {
            return Ok(());
        }
        if rekey(&self.pool, &current).await.is_err() {
            return Err(StorageError::KeyRotation);
        }
        Err(StorageError::KeyRotation)
    }

    /// Creates an encrypted, atomic backup after checkpointing the WAL.
    pub async fn backup_to(&self, destination: impl AsRef<Path>) -> Result<(), StorageError> {
        let source = self.database_path.as_ref().ok_or(StorageError::EncryptionRequired)?;
        let destination = destination.as_ref();
        if destination.exists() {
            return Err(StorageError::BackupDestinationExists);
        }
        if let Some(parent) = destination.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(StorageError::Backup)?;
        }
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&self.pool)
            .await
            .map_err(StorageError::Connection)?;
        let temporary =
            destination.with_extension(format!("walle-backup-{}.tmp", std::process::id()));
        if temporary.exists() {
            return Err(StorageError::BackupDestinationExists);
        }
        let result = (|| {
            fs::copy(source, &temporary).map_err(StorageError::Backup)?;
            // Windows flushes a file only through a handle opened for writing;
            // a read-only handle makes sync_all fail with "Access is denied".
            fs::OpenOptions::new()
                .write(true)
                .open(&temporary)
                .map_err(StorageError::Backup)?
                .sync_all()
                .map_err(StorageError::Backup)?;
            fs::rename(&temporary, destination).map_err(StorageError::Backup)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }

    /// Closes the pool without removing the protected key.
    pub async fn close(self) {
        self.pool.close().await;
    }

    /// Closes the pool and explicitly removes the database key from the vault.
    pub async fn remove_database_key(self) -> Result<(), StorageError> {
        let key_manager = self.key_manager.ok_or(StorageError::EncryptionRequired)?;
        self.pool.close().await;
        key_manager.delete()
    }
}

fn prepare_database_path(path: &Path) -> Result<(), StorageError> {
    if path.as_os_str().is_empty() || path == Path::new(":memory:") {
        return Err(StorageError::InvalidDatabasePath);
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(StorageError::Path)?;
    }
    Ok(())
}

fn encrypted_options(path: &Path, key: &SecretValue) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .pragma("key", format!("\"x'{}'\"", key.expose()))
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5))
        .journal_mode(SqliteJournalMode::Wal)
}

async fn verify_sqlcipher(
    pool: &SqlitePool,
    check_integrity: bool,
) -> Result<String, StorageError> {
    let version: String = sqlx::query_scalar("PRAGMA cipher_version")
        .fetch_one(pool)
        .await
        .map_err(StorageError::Connection)?;
    if version.trim().is_empty() {
        return Err(StorageError::EncryptionUnavailable);
    }
    if check_integrity {
        let integrity: Option<String> = sqlx::query_scalar("PRAGMA cipher_integrity_check")
            .fetch_optional(pool)
            .await
            .map_err(StorageError::Connection)?;
        if let Some(result) = integrity
            && result.trim() != "ok"
        {
            return Err(StorageError::IntegrityCheckFailed(result));
        }
    }
    Ok(version)
}

async fn rekey(pool: &SqlitePool, key: &SecretValue) -> Result<(), StorageError> {
    let statement = format!("PRAGMA rekey = \"x'{}'\";", key.expose());
    sqlx::query(&statement).execute(pool).await.map_err(|_| StorageError::KeyRotation)?;
    Ok(())
}
