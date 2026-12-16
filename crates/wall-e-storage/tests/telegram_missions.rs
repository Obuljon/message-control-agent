//! Conversation task rows (ADR-0034) with synthetic data only.

use wall_e_core::models::{
    Account, AccountKind, AccountState, Capabilities, Chat, ChatKind, Platform,
};
use wall_e_core::ports::{AccountRepository, ChatRepository};
use wall_e_core::value_objects::{DisplayName, UtcTimestamp};
use wall_e_core::{AccountId, ChatId, PortError, RemoteId};
use wall_e_storage::{SqliteRepositories, SqliteStore, StoredMission};

fn timestamp() -> UtcTimestamp {
    UtcTimestamp::parse("2026-12-13T00:00:00Z").unwrap()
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

fn mission(id: &str, account: &str, chat: &str, status: &str, at: i64) -> StoredMission {
    StoredMission {
        id: id.to_owned(),
        account_id: AccountId::new(account).unwrap(),
        chat_id: ChatId::new(chat).unwrap(),
        status: status.to_owned(),
        data_json: format!("{{\"status\":\"{status}\"}}"),
        updated_at_ms: at,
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
async fn missions_round_trip_update_list_and_delete() {
    let (_store, repositories) = seeded().await;
    repositories
        .store_telegram_mission(&mission("m1", "account-a", "chat-a", "active", 1))
        .await
        .unwrap();
    repositories
        .store_telegram_mission(&mission("m2", "account-a", "chat-a", "done", 2))
        .await
        .unwrap();
    repositories
        .store_telegram_mission(&mission("m1", "account-a", "chat-a", "stopped", 3))
        .await
        .unwrap();

    let listed = repositories.list_telegram_missions(10).await.unwrap();
    assert_eq!(listed.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["m1", "m2"]);
    assert_eq!(listed[0].status, "stopped");
    assert_eq!(listed[0].data_json, "{\"status\":\"stopped\"}");
    assert_eq!(repositories.list_telegram_missions(1).await.unwrap().len(), 1);

    repositories.delete_telegram_mission("m2").await.unwrap();
    repositories.delete_telegram_mission("missing").await.unwrap();
    assert_eq!(repositories.list_telegram_missions(10).await.unwrap().len(), 1);
}

#[tokio::test]
async fn missions_are_bound_to_the_chat_account() {
    let (_store, repositories) = seeded().await;
    let foreign = repositories
        .store_telegram_mission(&mission("m1", "account-b", "chat-a", "active", 1))
        .await;
    assert!(matches!(foreign, Err(PortError::Conflict)));
    let missing = repositories
        .store_telegram_mission(&mission("m1", "account-a", "chat-x", "active", 1))
        .await;
    assert!(matches!(missing, Err(PortError::NotFound)));
}

#[tokio::test]
async fn missions_are_removed_with_their_account() {
    let (_store, repositories) = seeded().await;
    repositories
        .store_telegram_mission(&mission("m1", "account-a", "chat-a", "active", 1))
        .await
        .unwrap();
    repositories.delete_account(&AccountId::new("account-a").unwrap()).await.unwrap();
    assert!(repositories.list_telegram_missions(10).await.unwrap().is_empty());
}
