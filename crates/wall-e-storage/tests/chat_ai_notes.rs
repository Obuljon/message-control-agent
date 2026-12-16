//! Per-chat AI notes (ADR-0030) with synthetic data only.

use wall_e_core::models::{
    Account, AccountKind, AccountState, Capabilities, Chat, ChatKind, Platform,
};
use wall_e_core::ports::{AccountRepository, ChatRepository};
use wall_e_core::value_objects::{DisplayName, UtcTimestamp};
use wall_e_core::{AccountId, ChatId, RemoteId};
use wall_e_storage::{SqliteRepositories, SqliteStore};

fn timestamp() -> UtcTimestamp {
    UtcTimestamp::parse("2026-12-12T00:00:00Z").unwrap()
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
        title: DisplayName::new("Synthetic friend").unwrap(),
        kind: ChatKind::Direct,
        updated_at: timestamp(),
    }
}

async fn seeded() -> (SqliteStore, SqliteRepositories) {
    let store = SqliteStore::connect_in_memory().await.unwrap();
    let repositories = store.repositories();
    repositories.insert_account(&account("account-a")).await.unwrap();
    repositories.insert_account(&account("account-b")).await.unwrap();
    repositories.insert_chat(&chat("chat-a", "account-a")).await.unwrap();
    (store, repositories)
}

#[tokio::test]
async fn notes_round_trip_replace_and_clear() {
    let (_store, repositories) = seeded().await;
    let account = AccountId::new("account-a").unwrap();
    let chat = ChatId::new("chat-a").unwrap();
    assert_eq!(repositories.load_chat_ai_note(&account, &chat).await.unwrap(), None);

    repositories
        .store_chat_ai_note(&account, &chat, "Old friend, likes football", 1)
        .await
        .unwrap();
    repositories.store_chat_ai_note(&account, &chat, "Classmate", 2).await.unwrap();
    assert_eq!(
        repositories.load_chat_ai_note(&account, &chat).await.unwrap().as_deref(),
        Some("Classmate")
    );

    repositories.store_chat_ai_note(&account, &chat, "", 3).await.unwrap();
    assert_eq!(repositories.load_chat_ai_note(&account, &chat).await.unwrap(), None);
}

#[tokio::test]
async fn notes_belong_to_their_account_and_go_with_the_chat() {
    let (_store, repositories) = seeded().await;
    let account = AccountId::new("account-a").unwrap();
    let other = AccountId::new("account-b").unwrap();
    let chat = ChatId::new("chat-a").unwrap();
    repositories.store_chat_ai_note(&account, &chat, "Neighbour", 1).await.unwrap();

    assert!(repositories.store_chat_ai_note(&other, &chat, "x", 2).await.is_err());
    assert_eq!(repositories.load_chat_ai_note(&other, &chat).await.unwrap(), None);

    repositories.delete_account(&account).await.unwrap();
    assert_eq!(repositories.load_chat_ai_note(&account, &chat).await.unwrap(), None);
}
