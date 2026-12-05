use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use serde_json::json;
use wall_e_core::events::{EventDisposition, InboundEvent};
use wall_e_core::models::{
    Account, AccountKind, AccountState, Capabilities, Chat, ChatKind, ConsentStatus, OutboxItem,
    Platform, RemoteTarget,
};
use wall_e_core::policy::{AutomationOperation, ChatPolicy, PermissionRequest, TargetScope};
use wall_e_core::ports::OutboxRepository;
use wall_e_core::ports::{AccountRepository, ChatRepository};
use wall_e_core::value_objects::{MessageBody, UtcTimestamp};
use wall_e_core::{AccountId, ChatId, IdentityId, OutboxId, PortError, RemoteId};
use wall_e_storage::SqliteStore;

use crate::mock::MockMessengerAdapter;
use crate::{
    AdapterError, AdapterRegistry, AuthorizedSend, ConnectionManager, ConnectionState,
    IncomingUpdate, RuntimeSupervisor, SUPPORTED_PLATFORMS, SendError, send_authorized,
};

#[derive(Clone, Default)]
struct FakeOutbox {
    keys: Arc<Mutex<HashSet<String>>>,
}

impl OutboxRepository for FakeOutbox {
    async fn enqueue(&self, item: &OutboxItem) -> Result<bool, PortError> {
        Ok(self.keys.lock().unwrap().insert(item.idempotency_key.clone()))
    }
}

fn timestamp() -> UtcTimestamp {
    UtcTimestamp::parse("2026-12-06T00:00:00Z").unwrap()
}

fn target() -> TargetScope {
    TargetScope {
        account_id: AccountId::new("account-1").unwrap(),
        chat_id: ChatId::new("chat-1").unwrap(),
        recipient_id: IdentityId::new("recipient-1").unwrap(),
    }
}

fn authorized_send() -> (ChatPolicy, AuthorizedSend) {
    let target = target();
    let mut policy = ChatPolicy::default_denied(target.clone(), timestamp());
    policy.enabled = true;
    policy.consent_status = ConsentStatus::Granted;
    policy.allowed_operations.insert(AutomationOperation::AutomatedSend);
    let item = OutboxItem {
        id: OutboxId::new("outbox-1").unwrap(),
        account_id: target.account_id.clone(),
        chat_id: target.chat_id.clone(),
        idempotency_key: "send-1".to_owned(),
        payload: json!({"body": "synthetic"}),
        state: "pending".to_owned(),
        attempts: 0,
        available_at: timestamp(),
        created_at: timestamp(),
    };
    let request = AuthorizedSend {
        account_id: target.account_id.clone(),
        chat_id: target.chat_id.clone(),
        recipient_id: target.recipient_id.clone(),
        remote_target: RemoteTarget::Chat(RemoteId::new("remote-chat").unwrap()),
        body: MessageBody::new("Synthetic send").unwrap(),
        outbox: item,
        permission: PermissionRequest {
            target,
            operation: AutomationOperation::AutomatedSend,
            expected_generation: 0,
            platform_capability: true,
        },
    };
    (policy, request)
}

#[test]
fn connection_state_machine_rejects_unsafe_transition() {
    assert!(matches!(
        ConnectionState::Disconnected.transition(ConnectionState::Connected),
        Err(AdapterError::InvalidTransition { .. })
    ));
    assert_eq!(
        ConnectionState::Disconnected.transition(ConnectionState::Connecting).unwrap(),
        ConnectionState::Connecting
    );
}

#[test]
fn supported_platform_identifiers_are_stable() {
    assert_eq!(SUPPORTED_PLATFORMS.len(), 6);
    assert!(SUPPORTED_PLATFORMS.contains(&Platform::Telegram));
    assert!(SUPPORTED_PLATFORMS.contains(&Platform::Whatsapp));
    assert!(SUPPORTED_PLATFORMS.contains(&Platform::Instagram));
    assert!(SUPPORTED_PLATFORMS.contains(&Platform::Viber));
    assert!(SUPPORTED_PLATFORMS.contains(&Platform::Max));
    assert!(SUPPORTED_PLATFORMS.contains(&Platform::Mock));
}

#[tokio::test]
async fn registry_and_connection_manager_are_platform_scoped() {
    let registry = AdapterRegistry::default();
    let mock = Arc::new(MockMessengerAdapter::new());
    registry.register(mock.clone()).unwrap();
    assert!(registry.register(mock).is_err());
    assert!(matches!(
        registry.get(Platform::Telegram),
        Err(AdapterError::UnsupportedPlatform(Platform::Telegram))
    ));
    let manager = ConnectionManager::new(registry);
    let account = AccountId::new("account-1").unwrap();
    assert_eq!(
        manager.connect(&account, Platform::Mock).await.unwrap(),
        ConnectionState::Connected
    );
    assert_eq!(manager.state(&account), ConnectionState::Connected);
    manager.disconnect(&account, Platform::Mock).await.unwrap();
    assert_eq!(manager.state(&account), ConnectionState::Disconnected);
}

#[tokio::test]
async fn authorized_send_persists_intent_and_never_sends_when_denied() {
    let (policy, request) = authorized_send();
    let outbox = FakeOutbox::default();
    let mock = MockMessengerAdapter::new();
    assert_eq!(
        send_authorized(&outbox, &mock, &policy, &request).await.unwrap(),
        crate::SendReceipt::Accepted
    );
    assert_eq!(mock.sent().len(), 1);
    let denied = ChatPolicy::default_denied(request.permission.target.clone(), timestamp());
    assert!(matches!(
        send_authorized(&outbox, &mock, &denied, &request).await,
        Err(SendError::PermissionDenied(_))
    ));
    assert_eq!(mock.sent().len(), 1);
    let mut mismatched = request.clone();
    mismatched.chat_id = ChatId::new("other-chat").unwrap();
    assert!(matches!(
        send_authorized(&outbox, &mock, &policy, &mismatched).await,
        Err(SendError::ScopeMismatch)
    ));
    let mut mismatched_outbox = request.clone();
    mismatched_outbox.outbox.account_id = AccountId::new("other-account").unwrap();
    assert!(matches!(
        send_authorized(&outbox, &mock, &policy, &mismatched_outbox).await,
        Err(SendError::ScopeMismatch)
    ));
}

#[tokio::test]
async fn supervisor_shutdown_cancels_owned_poll_loop() {
    let registry = AdapterRegistry::default();
    let mock = Arc::new(MockMessengerAdapter::new());
    registry.register(mock.clone()).unwrap();
    let (mut supervisor, mut receiver) = RuntimeSupervisor::new(2);
    supervisor.spawn_poll_loop(mock, AccountId::new("account-1").unwrap());
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(30), receiver.recv()).await.is_err()
    );
    supervisor.shutdown().await.unwrap();
}

#[tokio::test]
async fn supervisor_reports_bounded_queue_overflow() {
    let mock = Arc::new(MockMessengerAdapter::new());
    let account = AccountId::new("account-1").unwrap();
    for index in 0..2 {
        mock.enqueue_update(IncomingUpdate {
            event: InboundEvent {
                account_id: account.clone(),
                remote_event_id: RemoteId::new(format!("event-{index}")).unwrap(),
                normalized_payload: json!({"synthetic": true}),
                received_at: timestamp(),
            },
            message: None,
            cursor: None,
        });
    }
    let (mut supervisor, _receiver) = RuntimeSupervisor::new(1);
    supervisor.spawn_poll_loop(mock, account);
    for _ in 0..4 {
        tokio::task::yield_now().await;
    }
    assert!(matches!(supervisor.shutdown().await, Err(AdapterError::QueueFull)));
}

#[tokio::test]
async fn incoming_processing_uses_phase_one_transactional_deduplication() {
    let store = SqliteStore::connect_in_memory().await.unwrap();
    let repositories = store.repositories();
    repositories
        .insert_account(&Account {
            id: AccountId::new("account-1").unwrap(),
            platform: Platform::Mock,
            account_kind: AccountKind::Bot,
            remote_id: RemoteId::new("remote-account").unwrap(),
            credential_ref: None,
            state: AccountState::Connected,
            capabilities: Capabilities::default(),
            created_at: timestamp(),
        })
        .await
        .unwrap();
    repositories
        .insert_chat(&Chat {
            id: ChatId::new("chat-1").unwrap(),
            account_id: AccountId::new("account-1").unwrap(),
            remote_chat_id: RemoteId::new("remote-chat").unwrap(),
            title: wall_e_core::DisplayName::new("Synthetic").unwrap(),
            kind: ChatKind::Direct,
            updated_at: timestamp(),
        })
        .await
        .unwrap();
    let update = IncomingUpdate {
        event: InboundEvent {
            account_id: AccountId::new("account-1").unwrap(),
            remote_event_id: RemoteId::new("event-1").unwrap(),
            normalized_payload: json!({"synthetic": true}),
            received_at: timestamp(),
        },
        message: None,
        cursor: None,
    };
    assert_eq!(
        crate::process_incoming(&repositories, update.clone()).await.unwrap(),
        EventDisposition::Inserted
    );
    assert_eq!(
        crate::process_incoming(&repositories, update).await.unwrap(),
        EventDisposition::Duplicate
    );
}
