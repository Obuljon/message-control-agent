use wall_e_core::{
    ScheduledTask, ScheduledTaskState, TaskAction, TaskId, TaskRepository, TaskRunId, TaskRunState,
    TaskSchedule, TimeZoneId, UtcTimestamp,
};
use wall_e_storage::SqliteStore;

fn timestamp(value: &str) -> UtcTimestamp {
    UtcTimestamp::parse(value).unwrap()
}

fn task(id: &str, state: ScheduledTaskState) -> ScheduledTask {
    let created = timestamp("2026-12-06T00:00:00Z");
    ScheduledTask {
        id: TaskId::new(id).unwrap(),
        name: "Synthetic scheduled notification".to_owned(),
        schedule: TaskSchedule::Interval { seconds: 60 },
        action: TaskAction::Notification {
            title: "Synthetic task".to_owned(),
            body: "Synthetic reminder".to_owned(),
        },
        state,
        timezone: TimeZoneId::new("Asia/Tashkent").unwrap(),
        next_due_at: Some(created.clone()),
        revision: 0,
        created_at: created.clone(),
        updated_at: created,
    }
}

#[tokio::test]
async fn task_claim_is_transactional_and_duplicate_safe() {
    let store = SqliteStore::connect_in_memory().await.unwrap();
    let repositories = store.repositories();
    repositories.create_task(&task("task-a", ScheduledTaskState::Enabled)).await.unwrap();
    let now = timestamp("2026-12-06T00:00:01Z");
    let next = timestamp("2026-12-06T00:01:00Z");
    let first = repositories
        .claim_due_task(
            &now,
            &TaskRunId::new("run-a").unwrap(),
            Some(&next),
            ScheduledTaskState::Enabled,
        )
        .await
        .unwrap();
    assert!(first.is_some());
    let duplicate = repositories
        .claim_due_task(
            &now,
            &TaskRunId::new("run-b").unwrap(),
            Some(&next),
            ScheduledTaskState::Enabled,
        )
        .await
        .unwrap();
    assert!(duplicate.is_none());
    let history = repositories.list_task_runs(&TaskId::new("task-a").unwrap()).await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].state, TaskRunState::Running);
}

#[tokio::test]
async fn disabled_tasks_are_not_claimed_and_restart_does_not_replay_runs() {
    let store = SqliteStore::connect_in_memory().await.unwrap();
    let repositories = store.repositories();
    repositories.create_task(&task("task-disabled", ScheduledTaskState::Disabled)).await.unwrap();
    let now = timestamp("2026-12-06T00:00:01Z");
    assert!(
        repositories
            .claim_due_task(
                &now,
                &TaskRunId::new("run-disabled").unwrap(),
                None,
                ScheduledTaskState::Disabled
            )
            .await
            .unwrap()
            .is_none()
    );
    repositories.create_task(&task("task-running", ScheduledTaskState::Enabled)).await.unwrap();
    let claim = repositories
        .claim_due_task(
            &now,
            &TaskRunId::new("run-running").unwrap(),
            Some(&timestamp("2026-12-06T00:01:00Z")),
            ScheduledTaskState::Enabled,
        )
        .await
        .unwrap();
    assert!(claim.is_some());
    assert_eq!(
        repositories.recover_running_task_runs(&timestamp("2026-12-06T00:02:00Z")).await.unwrap(),
        1
    );
    let history = repositories.list_task_runs(&TaskId::new("task-running").unwrap()).await.unwrap();
    assert_eq!(history[0].state, TaskRunState::Interrupted);
}

#[tokio::test]
async fn task_updates_use_revision_and_isolated_history() {
    let store = SqliteStore::connect_in_memory().await.unwrap();
    let repositories = store.repositories();
    let original = task("task-isolated", ScheduledTaskState::Disabled);
    repositories.create_task(&original).await.unwrap();
    let mut edited = original.clone();
    edited.name = "Edited synthetic task".to_owned();
    edited.updated_at = timestamp("2026-12-06T00:03:00Z");
    repositories.update_task(&edited, 0).await.unwrap();
    assert!(repositories.update_task(&edited, 0).await.is_err());
    assert!(
        repositories
            .list_task_runs(&TaskId::new("task-isolated").unwrap())
            .await
            .unwrap()
            .is_empty()
    );
}
