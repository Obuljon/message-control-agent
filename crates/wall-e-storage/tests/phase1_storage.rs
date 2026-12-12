use serde_json::json;
use wall_e_core::events::{EventDisposition, InboundEvent, SyncCursor};
use wall_e_core::models::{
    Account, AccountKind, AccountState, Capabilities, Chat, ChatKind, DeliveryState,
    MessageDirection, MessageOrigin, OutboxItem, Platform, UnifiedMessage,
};
use wall_e_core::policy::{ChatPolicy, TargetScope};
use wall_e_core::ports::{
    AccountRepository, ChatRepository, EventRepository, MessageRepository, OutboxRepository,
    PolicyRepository,
};
use wall_e_core::value_objects::{DisplayName, MessageBody, UtcTimestamp};
use wall_e_core::{AccountId, ChatId, IdentityId, MessageId, OutboxId, RemoteId};
use wall_e_storage::SqliteStore;

fn timestamp(value: &str) -> UtcTimestamp {
    UtcTimestamp::parse(value).expect("synthetic timestamp is valid")
}

fn account(id: &str) -> Account {
    Account {
        id: AccountId::new(id).unwrap(),
        platform: Platform::Mock,
        account_kind: AccountKind::Bot,
        remote_id: RemoteId::new(format!("remote-{id}")).unwrap(),
        credential_ref: None,
        state: AccountState::Connected,
        capabilities: Capabilities {
            inbound_updates: true,
            outbound_text: true,
            ..Capabilities::default()
        },
        created_at: timestamp("2026-12-06T00:00:00Z"),
    }
}

fn chat(id: &str, account_id: &str) -> Chat {
    Chat {
        id: ChatId::new(id).unwrap(),
        account_id: AccountId::new(account_id).unwrap(),
        remote_chat_id: RemoteId::new(format!("remote-{id}")).unwrap(),
        title: DisplayName::new(format!("Synthetic {id}")).unwrap(),
        kind: ChatKind::Direct,
        updated_at: timestamp("2026-12-06T00:00:00Z"),
    }
}

fn message(id: &str, account_id: &str, chat_id: &str) -> UnifiedMessage {
    UnifiedMessage {
        id: MessageId::new(id).unwrap(),
        account_id: AccountId::new(account_id).unwrap(),
        chat_id: ChatId::new(chat_id).unwrap(),
        remote_message_id: Some(RemoteId::new(format!("remote-{id}")).unwrap()),
        sender_identity: IdentityId::new("synthetic-sender").unwrap(),
        recipient_identity: Some(IdentityId::new("synthetic-recipient").unwrap()),
        body: MessageBody::new("Synthetic message").unwrap(),
        direction: MessageDirection::Inbound,
        source_timestamp: timestamp("2026-12-06T00:00:01Z"),
        local_received_at: timestamp("2026-12-06T00:00:02Z"),
        reply_to_remote_id: None,
        origin: MessageOrigin::Remote,
        delivery_state: DeliveryState::Delivered,
    }
}

async fn seeded_store() -> (SqliteStore, wall_e_storage::SqliteRepositories) {
    let store = SqliteStore::connect_in_memory().await.unwrap();
    let repositories = store.repositories();
    repositories.insert_account(&account("account-a")).await.unwrap();
    repositories.insert_chat(&chat("chat-a", "account-a")).await.unwrap();
    (store, repositories)
}

#[tokio::test]
async fn account_chat_and_message_round_trip_preserves_scope() {
    let (store, repositories) = seeded_store().await;
    let stored_account =
        repositories.load_account(&AccountId::new("account-a").unwrap()).await.unwrap().unwrap();
    assert_eq!(stored_account.remote_id.as_str(), "remote-account-a");

    repositories.insert_message(&message("message-a", "account-a", "chat-a")).await.unwrap();
    let messages = repositories.list_messages(&ChatId::new("chat-a").unwrap()).await.unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].account_id.as_str(), "account-a");
    assert_eq!(store.message_count().await.unwrap(), 1);
}

#[tokio::test]
async fn account_auth_required_state_round_trips_with_snake_case_storage_value() {
    let store = SqliteStore::connect_in_memory().await.unwrap();
    let repositories = store.repositories();
    let mut account = account("telegram-primary");
    account.platform = Platform::Telegram;
    account.account_kind = AccountKind::Personal;
    account.state = AccountState::AuthRequired;
    repositories.insert_account(&account).await.unwrap();

    let loaded = repositories
        .load_account(&AccountId::new("telegram-primary").unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded.platform, Platform::Telegram);
    assert_eq!(loaded.account_kind, AccountKind::Personal);
    assert_eq!(loaded.state, AccountState::AuthRequired);
}

#[tokio::test]
async fn message_cannot_cross_account_chat_boundary() {
    let (_store, repositories) = seeded_store().await;
    repositories.insert_account(&account("account-b")).await.unwrap();
    repositories.insert_chat(&chat("chat-b", "account-b")).await.unwrap();

    let result =
        repositories.insert_message(&message("message-cross", "account-a", "chat-b")).await;
    assert!(matches!(result, Err(wall_e_core::PortError::Conflict)));
}

#[tokio::test]
async fn duplicate_events_are_ignored_and_do_not_duplicate_messages_or_cursors() {
    let (store, repositories) = seeded_store().await;
    let event = InboundEvent {
        account_id: AccountId::new("account-a").unwrap(),
        remote_event_id: RemoteId::new("event-a").unwrap(),
        normalized_payload: json!({"kind": "message", "synthetic": true}),
        received_at: timestamp("2026-12-06T00:00:03Z"),
    };
    let cursor = SyncCursor {
        account_id: AccountId::new("account-a").unwrap(),
        stream: "inbox".parse().unwrap(),
        cursor: "cursor-1".parse().unwrap(),
        updated_at: timestamp("2026-12-06T00:00:03Z"),
    };
    let first = repositories
        .persist_inbound_event(
            &event,
            Some(&message("message-event", "account-a", "chat-a")),
            Some(&cursor),
        )
        .await
        .unwrap();
    let second = repositories
        .persist_inbound_event(
            &event,
            Some(&message("message-event", "account-a", "chat-a")),
            Some(&cursor),
        )
        .await
        .unwrap();

    assert_eq!(first, EventDisposition::Inserted);
    assert_eq!(second, EventDisposition::Duplicate);
    assert_eq!(store.inbound_event_count().await.unwrap(), 1);
    assert_eq!(store.message_count().await.unwrap(), 1);
}

#[tokio::test]
async fn event_transaction_rolls_back_when_message_scope_is_invalid() {
    let (store, repositories) = seeded_store().await;
    repositories.insert_account(&account("account-b")).await.unwrap();
    repositories.insert_chat(&chat("chat-b", "account-b")).await.unwrap();
    let event = InboundEvent {
        account_id: AccountId::new("account-a").unwrap(),
        remote_event_id: RemoteId::new("event-rollback").unwrap(),
        normalized_payload: json!({"synthetic": true}),
        received_at: timestamp("2026-12-06T00:00:04Z"),
    };

    let result = repositories
        .persist_inbound_event(
            &event,
            Some(&message("message-rollback", "account-a", "chat-b")),
            None,
        )
        .await;
    assert!(matches!(result, Err(wall_e_core::PortError::Conflict)));
    assert_eq!(store.inbound_event_count().await.unwrap(), 0);
    assert_eq!(store.message_count().await.unwrap(), 0);
}

#[tokio::test]
async fn policy_repository_keeps_default_denial_and_exact_target() {
    let (_store, repositories) = seeded_store().await;
    let target = TargetScope {
        account_id: AccountId::new("account-a").unwrap(),
        chat_id: ChatId::new("chat-a").unwrap(),
        recipient_id: IdentityId::new("recipient-a").unwrap(),
    };
    let policy = ChatPolicy::default_denied(target.clone(), timestamp("2026-12-06T00:00:00Z"));
    repositories.upsert_policy(&policy).await.unwrap();
    let loaded = repositories.load_policy(&target).await.unwrap().unwrap();
    assert!(!loaded.enabled);
    assert!(loaded.allowed_operations.is_empty());
}

#[tokio::test]
async fn outbox_enqueue_is_scoped_and_idempotent() {
    let (_store, repositories) = seeded_store().await;
    let item = OutboxItem {
        id: OutboxId::new("outbox-a").unwrap(),
        account_id: AccountId::new("account-a").unwrap(),
        chat_id: ChatId::new("chat-a").unwrap(),
        idempotency_key: "synthetic-send-1".to_owned(),
        payload: json!({"body": "synthetic"}),
        state: "pending".to_owned(),
        attempts: 0,
        available_at: timestamp("2026-12-06T00:00:00Z"),
        created_at: timestamp("2026-12-06T00:00:00Z"),
    };
    assert!(repositories.enqueue(&item).await.unwrap());
    assert!(!repositories.enqueue(&item).await.unwrap());
}
