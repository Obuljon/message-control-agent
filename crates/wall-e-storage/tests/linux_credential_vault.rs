use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use wall_e_platform::OsCredentialStore;
use wall_e_storage::SqliteStore;

#[tokio::test]
#[ignore = "requires a Linux desktop Secret Service session"]
async fn opens_and_closes_encrypted_storage_with_the_native_vault() {
    OsCredentialStore::probe().expect("the native credential vault must be available");

    static NEXT: AtomicU64 = AtomicU64::new(0);
    let directory = std::env::temp_dir().join(format!(
        "walle-native-vault-storage-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join("walle.db");
    let credentials = Arc::new(OsCredentialStore);
    let store = SqliteStore::connect_encrypted(&path, credentials, "native-vault-test")
        .await
        .expect("encrypted storage must open with the native credential vault");
    assert!(!store.encryption_version().await.unwrap().is_empty());
    store.remove_database_key().await.unwrap();
    assert!(path.exists());
    fs::remove_dir_all(directory).unwrap();
}
