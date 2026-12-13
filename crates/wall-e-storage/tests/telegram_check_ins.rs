//! Check-in round rows (ADR-0037) with synthetic data only.

use wall_e_core::models::{Account, AccountKind, AccountState, Capabilities, Platform};
use wall_e_core::ports::AccountRepository;
use wall_e_core::{
    AccountId, PortError, RemoteId, ScheduledTask, ScheduledTaskState, TaskAction, TaskId,
    TaskRepository, TaskSchedule, TimeZoneId, UtcTimestamp,
};
use wall_e_storage::{SqliteRepositories, SqliteStore, StoredCheckInRound};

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

fn task(id: &str) -> ScheduledTask {
    ScheduledTask {
        id: TaskId::new(id).unwrap(),
        name: "Synthetic check-in".to_owned(),
        schedule: TaskSchedule::Daily { hour: 9, minute: 0 },
        action: TaskAction::Notification {
            title: "Synthetic".to_owned(),
            body: "Synthetic".to_owned(),
        },
        state: ScheduledTaskState::Enabled,
        timezone: TimeZoneId::new("Asia/Tashkent").unwrap(),
        next_due_at: Some(timestamp()),
        revision: 0,
        created_at: timestamp(),
        updated_at: timestamp(),
    }
}

fn round(id: &str, task: &str, account: &str, status: &str, started: i64) -> StoredCheckInRound {
    StoredCheckInRound {
        id: id.to_owned(),
        task_id: TaskId::new(task).unwrap(),
        account_id: AccountId::new(account).unwrap(),
        status: status.to_owned(),
        data_json: format!("{{\"status\":\"{status}\"}}"),
        started_at_ms: started,
        updated_at_ms: started,
    }
}

async fn seeded() -> (SqliteStore, SqliteRepositories) {
    let store = SqliteStore::connect_in_memory().await.unwrap();
    let repositories = store.repositories();
    repositories.insert_account(&account("account-a")).await.unwrap();
    repositories.insert_account(&account("account-b")).await.unwrap();
    repositories.create_task(&task("task-a")).await.unwrap();
    repositories.create_task(&task("task-b")).await.unwrap();
    (store, repositories)
}

#[tokio::test]
async fn rounds_round_trip_update_list_and_expire() {
    let (_store, repositories) = seeded().await;
    repositories
        .store_check_in_round(&round("r1", "task-a", "account-a", "open", 10))
        .await
        .unwrap();
    repositories
        .store_check_in_round(&round("r2", "task-a", "account-a", "open", 20))
        .await
        .unwrap();
    repositories
        .store_check_in_round(&round("r1", "task-a", "account-a", "closed", 10))
        .await
        .unwrap();
    let listed = repositories.list_check_in_rounds(10).await.unwrap();
    assert_eq!(listed.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["r2", "r1"]);
    assert_eq!(listed[1].status, "closed");
    assert_eq!(listed[1].data_json, "{\"status\":\"closed\"}");
    assert_eq!(repositories.list_check_in_rounds(1).await.unwrap().len(), 1);
    assert_eq!(repositories.delete_check_in_rounds_before(15).await.unwrap(), 1);
    assert_eq!(repositories.list_check_in_rounds(10).await.unwrap().len(), 1);
}

#[tokio::test]
async fn rounds_never_move_to_another_task_or_account() {
    let (_store, repositories) = seeded().await;
    repositories
        .store_check_in_round(&round("r1", "task-a", "account-a", "open", 1))
        .await
        .unwrap();
    let moved =
        repositories.store_check_in_round(&round("r1", "task-b", "account-a", "open", 1)).await;
    assert!(matches!(moved, Err(PortError::Conflict)));
    let foreign =
        repositories.store_check_in_round(&round("r1", "task-a", "account-b", "open", 1)).await;
    assert!(matches!(foreign, Err(PortError::Conflict)));
    let missing_task =
        repositories.store_check_in_round(&round("r2", "task-x", "account-a", "open", 1)).await;
    assert!(missing_task.is_err());
}

#[tokio::test]
async fn rounds_are_removed_with_their_task_or_account() {
    let (_store, repositories) = seeded().await;
    repositories
        .store_check_in_round(&round("r1", "task-a", "account-a", "open", 1))
        .await
        .unwrap();
    repositories
        .store_check_in_round(&round("r2", "task-b", "account-b", "open", 2))
        .await
        .unwrap();
    repositories.delete_task(&TaskId::new("task-a").unwrap()).await.unwrap();
    let left = repositories.list_check_in_rounds(10).await.unwrap();
    assert_eq!(left.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["r2"]);
    repositories.delete_account(&AccountId::new("account-b").unwrap()).await.unwrap();
    assert!(repositories.list_check_in_rounds(10).await.unwrap().is_empty());
}

#[tokio::test]
async fn one_round_can_be_deleted() {
    let (_store, repositories) = seeded().await;
    repositories
        .store_check_in_round(&round("r1", "task-a", "account-a", "closed", 1))
        .await
        .unwrap();
    repositories
        .store_check_in_round(&round("r2", "task-a", "account-a", "open", 2))
        .await
        .unwrap();
    assert!(repositories.delete_check_in_round("r1").await.unwrap());
    assert!(!repositories.delete_check_in_round("r1").await.unwrap());
    let left = repositories.list_check_in_rounds(10).await.unwrap();
    assert_eq!(left.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["r2"]);
}
