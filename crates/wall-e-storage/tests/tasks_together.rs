//! Creating several tasks at once (ADR-0038) with synthetic data only.

use wall_e_core::{
    ScheduledTask, ScheduledTaskState, TaskAction, TaskId, TaskRepository, TaskSchedule,
    TimeZoneId, UtcTimestamp,
};
use wall_e_storage::SqliteStore;

fn task(id: &str, name: &str) -> ScheduledTask {
    let at = UtcTimestamp::parse("2026-12-13T04:00:00Z").unwrap();
    ScheduledTask {
        id: TaskId::new(id).unwrap(),
        name: name.to_owned(),
        schedule: TaskSchedule::Daily { hour: 9, minute: 0 },
        action: TaskAction::Notification {
            title: "Synthetic".to_owned(),
            body: "Synthetic".to_owned(),
        },
        state: ScheduledTaskState::Enabled,
        timezone: TimeZoneId::new("Asia/Tashkent").unwrap(),
        next_due_at: Some(at.clone()),
        revision: 0,
        created_at: at.clone(),
        updated_at: at,
    }
}

#[tokio::test]
async fn tasks_are_created_together_and_enabled() {
    let store = SqliteStore::connect_in_memory().await.unwrap();
    let repositories = store.repositories();
    repositories.create_tasks_together(&[task("t1", "One"), task("t2", "Two")]).await.unwrap();
    let tasks = repositories.list_tasks().await.unwrap();
    assert_eq!(tasks.len(), 2);
    assert!(tasks.iter().all(|task| task.state == ScheduledTaskState::Enabled));
}

#[tokio::test]
async fn one_bad_task_creates_none() {
    let store = SqliteStore::connect_in_memory().await.unwrap();
    let repositories = store.repositories();
    repositories.create_task(&task("taken", "Existing")).await.unwrap();
    // The second ID already exists, so the whole batch is rolled back.
    let result =
        repositories.create_tasks_together(&[task("new-1", "New"), task("taken", "Again")]).await;
    assert!(result.is_err());
    let names: Vec<String> =
        repositories.list_tasks().await.unwrap().into_iter().map(|task| task.name).collect();
    assert_eq!(names, ["Existing"]);
    // An invalid task is refused before anything is written.
    let invalid =
        repositories.create_tasks_together(&[task("new-2", "Ok"), task("new-3", "")]).await;
    assert!(invalid.is_err());
    assert_eq!(repositories.list_tasks().await.unwrap().len(), 1);
}
