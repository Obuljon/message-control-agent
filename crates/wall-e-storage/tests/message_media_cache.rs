//! Media cache behaviour with synthetic bytes only.

use wall_e_core::models::{
    Account, AccountKind, AccountState, Capabilities, Chat, ChatKind, Platform,
};
use wall_e_core::ports::{AccountRepository, ChatRepository};
use wall_e_core::value_objects::{DisplayName, UtcTimestamp};
use wall_e_core::{AccountId, ChatId, RemoteId};
use wall_e_storage::{CachedMessageMedia, SqliteRepositories, SqliteStore};

fn timestamp() -> UtcTimestamp {
    UtcTimestamp::parse("2026-12-11T00:00:00Z").unwrap()
}

fn account(id: &str) -> Account {
    Account {
        id: AccountId::new(id).unwrap(),
        platform: Platform::Telegram,
        account_kind: AccountKind::Personal,
        remote_id: RemoteId::new(format!("remote-{id}")).unwrap(),
        credential_ref: None,
        state: AccountState::Connected,
        capabilities: Capabilities::default(),
        created_at: timestamp(),
    }
}

fn chat(id: &str, account_id: &str) -> Chat {
    Chat {
        id: ChatId::new(id).unwrap(),
        account_id: AccountId::new(account_id).unwrap(),
        remote_chat_id: RemoteId::new(format!("remote-{id}")).unwrap(),
        title: DisplayName::new("Synthetic chat").unwrap(),
        kind: ChatKind::Direct,
        updated_at: timestamp(),
    }
}

fn media(byte: u8, len: usize) -> CachedMessageMedia {
    CachedMessageMedia { mime_type: "image/jpeg".to_owned(), bytes: vec![byte; len] }
}

async fn seeded() -> (SqliteStore, SqliteRepositories) {
    let store = SqliteStore::connect_in_memory().await.unwrap();
    let repositories = store.repositories();
    repositories.insert_account(&account("account-a")).await.unwrap();
    repositories.insert_account(&account("account-b")).await.unwrap();
    repositories.insert_chat(&chat("chat-a", "account-a")).await.unwrap();
    repositories.insert_chat(&chat("chat-b", "account-b")).await.unwrap();
    (store, repositories)
}

fn ids(account: &str, chat: &str, message: &str) -> (AccountId, ChatId, RemoteId) {
    (AccountId::new(account).unwrap(), ChatId::new(chat).unwrap(), RemoteId::new(message).unwrap())
}

#[tokio::test]
async fn stored_media_round_trips_for_its_own_account_only() {
    let (_store, repositories) = seeded().await;
    let (account, chat, message) = ids("account-a", "chat-a", "101");
    repositories
        .store_message_media(&account, &chat, &message, &media(7, 32), 1, 1_000)
        .await
        .unwrap();

    let loaded = repositories.load_message_media(&account, &chat, &message, 2).await.unwrap();
    assert_eq!(loaded, Some(media(7, 32)));

    let other_account = AccountId::new("account-b").unwrap();
    assert_eq!(
        repositories.load_message_media(&other_account, &chat, &message, 3).await.unwrap(),
        None
    );
}

#[tokio::test]
async fn media_cannot_be_stored_under_another_accounts_chat() {
    let (_store, repositories) = seeded().await;
    let (account, _, message) = ids("account-a", "chat-a", "101");
    let foreign_chat = ChatId::new("chat-b").unwrap();
    assert!(
        repositories
            .store_message_media(&account, &foreign_chat, &message, &media(1, 8), 1, 1_000)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn least_recently_used_media_is_evicted_beyond_the_cap() {
    let (_store, repositories) = seeded().await;
    let (account, chat, first) = ids("account-a", "chat-a", "1");
    let second = RemoteId::new("2").unwrap();
    let third = RemoteId::new("3").unwrap();
    repositories
        .store_message_media(&account, &chat, &first, &media(1, 40), 10, 100)
        .await
        .unwrap();
    repositories
        .store_message_media(&account, &chat, &second, &media(2, 40), 20, 100)
        .await
        .unwrap();
    // Touch the first entry so the second becomes least recently used.
    repositories.load_message_media(&account, &chat, &first, 30).await.unwrap();
    repositories
        .store_message_media(&account, &chat, &third, &media(3, 40), 40, 100)
        .await
        .unwrap();

    assert!(repositories.load_message_media(&account, &chat, &first, 50).await.unwrap().is_some());
    assert!(repositories.load_message_media(&account, &chat, &second, 50).await.unwrap().is_none());
    assert!(repositories.load_message_media(&account, &chat, &third, 50).await.unwrap().is_some());
    assert_eq!(repositories.message_media_cache_bytes().await.unwrap(), 80);
}

#[tokio::test]
async fn media_larger_than_the_cap_is_not_stored() {
    let (_store, repositories) = seeded().await;
    let (account, chat, message) = ids("account-a", "chat-a", "1");
    repositories
        .store_message_media(&account, &chat, &message, &media(1, 200), 1, 100)
        .await
        .unwrap();
    assert_eq!(repositories.message_media_cache_bytes().await.unwrap(), 0);
}

#[tokio::test]
async fn removing_an_account_removes_its_cached_media() {
    let (_store, repositories) = seeded().await;
    let (account, chat, message) = ids("account-a", "chat-a", "1");
    repositories
        .store_message_media(&account, &chat, &message, &media(1, 16), 1, 100)
        .await
        .unwrap();
    repositories.delete_account(&account).await.unwrap();
    assert_eq!(repositories.message_media_cache_bytes().await.unwrap(), 0);
}

#[tokio::test]
async fn chat_photos_are_replaced_when_the_photo_changes() {
    let (_store, repositories) = seeded().await;
    let account = AccountId::new("account-a").unwrap();
    let chat = ChatId::new("chat-a").unwrap();
    repositories.store_chat_photo(&account, &chat, "photo-1", &media(1, 8), 1).await.unwrap();
    assert_eq!(
        repositories.load_chat_photo(&account, &chat, "photo-1").await.unwrap(),
        Some(media(1, 8))
    );

    repositories.store_chat_photo(&account, &chat, "photo-2", &media(2, 8), 2).await.unwrap();
    assert_eq!(repositories.load_chat_photo(&account, &chat, "photo-1").await.unwrap(), None);
    assert_eq!(
        repositories.load_chat_photo(&account, &chat, "photo-2").await.unwrap(),
        Some(media(2, 8))
    );

    let other = AccountId::new("account-b").unwrap();
    assert_eq!(repositories.load_chat_photo(&other, &chat, "photo-2").await.unwrap(), None);
    assert!(
        repositories.store_chat_photo(&other, &chat, "photo-3", &media(3, 8), 3).await.is_err()
    );
}
