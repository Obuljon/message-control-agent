use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use wall_e_core::models::{
    Account, AccountKind, AccountState, Capabilities, Chat, ChatKind, DeliveryState,
    MessageDirection, MessageOrigin, UnifiedMessage,
};
use wall_e_core::ports::{AccountRepository, ChatRepository, MessageRepository};
use wall_e_core::value_objects::{DisplayName, MessageBody, UtcTimestamp};
use wall_e_core::{
    AccountId, ChatId, CredentialError, CredentialKey, CredentialStore, IdentityId, MessageId,
    RemoteId, SecretValue,
};
use wall_e_platform::MockCredentialStore;
use wall_e_storage::{SqliteStore, StorageError};

struct SyntheticDirectory(std::path::PathBuf);

impl SyntheticDirectory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "walle-encrypted-storage-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for SyntheticDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn database_path(directory: &SyntheticDirectory, name: &str) -> std::path::PathBuf {
    directory.path().join(name)
}

fn database_key(database_id: &str) -> CredentialKey {
    CredentialKey::new(format!("walle:database:{database_id}")).unwrap()
}

struct ReplaceFailingCredentialStore {
    value: Mutex<Option<SecretValue>>,
}

impl ReplaceFailingCredentialStore {
    fn new() -> Self {
        Self { value: Mutex::new(None) }
    }
}

impl CredentialStore for ReplaceFailingCredentialStore {
    fn create(&self, _key: &CredentialKey, value: &SecretValue) -> Result<(), CredentialError> {
        let mut stored = self.value.lock().unwrap();
        if stored.is_some() {
            return Err(CredentialError::AlreadyExists);
        }
        *stored = Some(value.clone());
        Ok(())
    }

    fn retrieve(&self, _key: &CredentialKey) -> Result<SecretValue, CredentialError> {
        self.value.lock().unwrap().clone().ok_or(CredentialError::NotFound)
    }

    fn replace(&self, _key: &CredentialKey, _value: &SecretValue) -> Result<(), CredentialError> {
        Err(CredentialError::OperationFailed)
    }

    fn delete(&self, _key: &CredentialKey) -> Result<(), CredentialError> {
        self.value.lock().unwrap().take();
        Ok(())
    }
}

fn timestamp(value: &str) -> UtcTimestamp {
    UtcTimestamp::parse(value).unwrap()
}

fn synthetic_account() -> Account {
    Account {
        id: AccountId::new("account-a").unwrap(),
        platform: wall_e_core::models::Platform::Mock,
        account_kind: AccountKind::Bot,
        remote_id: RemoteId::new("remote-account-a").unwrap(),
        credential_ref: None,
        state: AccountState::Connected,
        capabilities: Capabilities { inbound_updates: true, ..Capabilities::default() },
        created_at: timestamp("2026-12-06T00:00:00Z"),
    }
}

fn synthetic_chat() -> Chat {
    Chat {
        id: ChatId::new("chat-a").unwrap(),
        account_id: AccountId::new("account-a").unwrap(),
        remote_chat_id: RemoteId::new("remote-chat-a").unwrap(),
        title: DisplayName::new("Synthetic chat").unwrap(),
        kind: ChatKind::Direct,
        updated_at: timestamp("2026-12-06T00:00:00Z"),
    }
}

fn synthetic_message() -> UnifiedMessage {
    UnifiedMessage {
        id: MessageId::new("message-a").unwrap(),
        account_id: AccountId::new("account-a").unwrap(),
        chat_id: ChatId::new("chat-a").unwrap(),
        remote_message_id: Some(RemoteId::new("remote-message-a").unwrap()),
        sender_identity: IdentityId::new("sender-a").unwrap(),
        recipient_identity: Some(IdentityId::new("recipient-a").unwrap()),
        body: MessageBody::new("synthetic-sensitive-body").unwrap(),
        direction: MessageDirection::Inbound,
        source_timestamp: timestamp("2026-12-06T00:00:01Z"),
        local_received_at: timestamp("2026-12-06T00:00:02Z"),
        reply_to_remote_id: None,
        origin: MessageOrigin::Remote,
        delivery_state: DeliveryState::Delivered,
    }
}

async fn create_database(path: &Path) -> (Arc<MockCredentialStore>, SqliteStore) {
    let credentials = Arc::new(MockCredentialStore::new());
    let store =
        SqliteStore::connect_encrypted(path, credentials.clone(), "synthetic-db").await.unwrap();
    (credentials, store)
}

#[tokio::test]
async fn creates_reopens_and_reports_real_sqlcipher() {
    let directory = SyntheticDirectory::new();
    let path = database_path(&directory, "walle.db");
    let (credentials, store) = create_database(&path).await;
    let version = store.encryption_version().await.unwrap();
    println!("verified SQLCipher version: {version}");
    assert!(!version.is_empty());
    store.close().await;

    let reopened =
        SqliteStore::connect_encrypted(&path, credentials, "synthetic-db").await.unwrap();
    assert_eq!(reopened.message_count().await.unwrap(), 0);
    reopened.close().await;
}

#[tokio::test]
async fn missing_locked_and_wrong_keys_fail_closed() {
    let directory = SyntheticDirectory::new();
    let path = database_path(&directory, "walle.db");
    let (credentials, store) = create_database(&path).await;
    store.close().await;

    let missing =
        SqliteStore::connect_encrypted(&path, Arc::new(MockCredentialStore::new()), "synthetic-db")
            .await;
    assert!(matches!(missing, Err(StorageError::MissingDatabaseKey)));

    let locked = SqliteStore::connect_encrypted(
        &path,
        Arc::new(MockCredentialStore::unavailable()),
        "synthetic-db",
    )
    .await;
    assert!(matches!(locked, Err(StorageError::CredentialStoreUnavailable)));

    let wrong_credentials = Arc::new(MockCredentialStore::new());
    wrong_credentials
        .create(&database_key("synthetic-db"), &SecretValue::new("00".repeat(32)).unwrap())
        .unwrap();
    let wrong = SqliteStore::connect_encrypted(&path, wrong_credentials, "synthetic-db").await;
    assert!(wrong.is_err());

    assert!(credentials.retrieve(&database_key("synthetic-db")).is_ok());
}

#[tokio::test]
async fn plaintext_file_is_not_converted_implicitly() {
    let directory = SyntheticDirectory::new();
    let path = database_path(&directory, "plaintext.db");
    let options = SqliteConnectOptions::new().filename(&path).create_if_missing(true);
    let pool = SqlitePoolOptions::new().max_connections(1).connect_with(options).await.unwrap();
    sqlx::query("CREATE TABLE synthetic_plaintext(value TEXT NOT NULL)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let result =
        SqliteStore::connect_encrypted(&path, Arc::new(MockCredentialStore::new()), "synthetic-db")
            .await;
    assert!(matches!(result, Err(StorageError::MissingDatabaseKey)));
    assert!(path.exists());
}

#[tokio::test]
async fn key_rotation_and_encrypted_backup_recover_with_the_vault_key() {
    let directory = SyntheticDirectory::new();
    let path = database_path(&directory, "walle.db");
    let backup = database_path(&directory, "backup.db");
    let (credentials, store) = create_database(&path).await;

    store.rotate_key().await.unwrap();
    store.backup_to(&backup).await.unwrap();
    store.close().await;

    let recovered =
        SqliteStore::connect_encrypted(&backup, credentials, "synthetic-db").await.unwrap();
    assert!(!recovered.encryption_version().await.unwrap().is_empty());
    recovered.close().await;
}

#[tokio::test]
async fn failed_key_rotation_rolls_back_to_the_original_key() {
    let directory = SyntheticDirectory::new();
    let path = database_path(&directory, "walle.db");
    let credentials = Arc::new(ReplaceFailingCredentialStore::new());
    let store =
        SqliteStore::connect_encrypted(&path, credentials.clone(), "synthetic-db").await.unwrap();

    assert!(matches!(store.rotate_key().await, Err(StorageError::KeyRotation)));
    store.close().await;

    let reopened =
        SqliteStore::connect_encrypted(&path, credentials, "synthetic-db").await.unwrap();
    assert_eq!(reopened.message_count().await.unwrap(), 0);
    reopened.close().await;
}

#[tokio::test]
async fn corrupted_encrypted_database_fails_closed() {
    let directory = SyntheticDirectory::new();
    let path = database_path(&directory, "corrupt.db");
    fs::write(&path, b"not a valid encrypted database").unwrap();
    let credentials = Arc::new(MockCredentialStore::new());
    credentials
        .create(&database_key("synthetic-db"), &SecretValue::new("00".repeat(32)).unwrap())
        .unwrap();

    let result = SqliteStore::connect_encrypted(&path, credentials, "synthetic-db").await;
    assert!(result.is_err());
}

#[tokio::test]
async fn encrypted_repository_transaction_rejects_invalid_message_without_partial_write() {
    let directory = SyntheticDirectory::new();
    let path = database_path(&directory, "walle.db");
    let (_credentials, store) = create_database(&path).await;
    let repositories = store.repositories();
    repositories.insert_account(&synthetic_account()).await.unwrap();

    let mut message = synthetic_message();
    message.chat_id = ChatId::new("missing-chat").unwrap();
    assert!(repositories.insert_message(&message).await.is_err());
    assert_eq!(store.message_count().await.unwrap(), 0);
    store.close().await;
}

#[tokio::test]
async fn sensitive_fixture_is_not_visible_in_database_or_wal_files() {
    let directory = SyntheticDirectory::new();
    let path = database_path(&directory, "walle.db");
    let (_credentials, store) = create_database(&path).await;
    let repositories = store.repositories();
    repositories.insert_account(&synthetic_account()).await.unwrap();
    repositories.insert_chat(&synthetic_chat()).await.unwrap();
    repositories.insert_message(&synthetic_message()).await.unwrap();
    drop(repositories);
    store.close().await;

    for candidate in
        [path.clone(), path.with_extension("db-wal"), path.with_extension("db-journal")]
    {
        if candidate.exists() {
            let contents = fs::read(candidate).unwrap();
            assert!(
                !contents
                    .windows(b"synthetic-sensitive-body".len())
                    .any(|window| { window == b"synthetic-sensitive-body" })
            );
        }
    }
    assert_ne!(&fs::read(&path).unwrap()[..16], b"SQLite format 3\0");
}

#[tokio::test]
async fn explicit_key_removal_blocks_reopening_without_deleting_database() {
    let directory = SyntheticDirectory::new();
    let path = database_path(&directory, "walle.db");
    let (credentials, store) = create_database(&path).await;
    store.remove_database_key().await.unwrap();
    assert!(path.exists());
    let result = SqliteStore::connect_encrypted(&path, credentials, "synthetic-db").await;
    assert!(matches!(result, Err(StorageError::MissingDatabaseKey)));
}
