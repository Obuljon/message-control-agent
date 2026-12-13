use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

use async_trait::async_trait;
use thiserror::Error;
use time::{Duration as CalendarDuration, OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use wall_e_core::{
    PortError, ScheduledTaskState, TaskAction, TaskId, TaskRepository, TaskRunId, TaskRunState,
    TaskSchedule, UtcTimestamp,
};

use crate::AutomationGate;

pub type RepositorySlot<R> = Arc<Mutex<Option<R>>>;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TaskExecutionError {
    #[error("task execution was cancelled")]
    Cancelled,
    #[error("task action is not permitted while automation is paused or stopped")]
    PermissionDenied,
    #[error("task action failed")]
    Failed,
    /// Failed with a reason safe to show the owner in the run history
    /// (never credentials or message content).
    #[error("{0}")]
    FailedWith(String),
}

#[async_trait]
pub trait TaskActionExecutor: Send + Sync {
    /// Runs one due action. `task_id` identifies the scheduled task, so an
    /// action that keeps state across runs (ADR-0037) can find its own.
    async fn execute(
        &self,
        task_id: &TaskId,
        action: &TaskAction,
        cancellation: &CancellationToken,
    ) -> Result<(), TaskExecutionError>;
}

pub trait SchedulerClock: Send + Sync {
    fn now(&self) -> UtcTimestamp;
}

#[derive(Debug, Default)]
pub struct SystemClock;

impl SchedulerClock for SystemClock {
    fn now(&self) -> UtcTimestamp {
        UtcTimestamp::parse(
            &OffsetDateTime::now_utc().format(&Rfc3339).expect("RFC3339 formatting is infallible"),
        )
        .expect("system UTC timestamp is valid")
    }
}

pub struct TaskScheduler<R, E, C = SystemClock> {
    repository: RepositorySlot<R>,
    executor: Arc<E>,
    clock: Arc<C>,
    gate: Arc<AutomationGate>,
    cancellation: CancellationToken,
    join: Arc<Mutex<Option<JoinHandle<()>>>>,
    next_run_id: Arc<AtomicU64>,
}

impl<R, E, C> Clone for TaskScheduler<R, E, C> {
    fn clone(&self) -> Self {
        Self {
            repository: self.repository.clone(),
            executor: self.executor.clone(),
            clock: self.clock.clone(),
            gate: self.gate.clone(),
            cancellation: self.cancellation.clone(),
            join: self.join.clone(),
            next_run_id: self.next_run_id.clone(),
        }
    }
}

impl<R, E> TaskScheduler<R, E, SystemClock>
where
    R: TaskRepository + Clone + 'static,
    E: TaskActionExecutor + 'static,
{
    pub fn start(
        handle: &tokio::runtime::Handle,
        repository: RepositorySlot<R>,
        executor: Arc<E>,
        gate: Arc<AutomationGate>,
    ) -> Self {
        Self::start_with_clock(handle, repository, executor, gate, Arc::new(SystemClock))
    }
}

impl<R, E, C> TaskScheduler<R, E, C>
where
    R: TaskRepository + Clone + 'static,
    E: TaskActionExecutor + 'static,
    C: SchedulerClock + 'static,
{
    pub fn start_with_clock(
        handle: &tokio::runtime::Handle,
        repository: RepositorySlot<R>,
        executor: Arc<E>,
        gate: Arc<AutomationGate>,
        clock: Arc<C>,
    ) -> Self {
        let cancellation = CancellationToken::new();
        let task_cancellation = cancellation.clone();
        let task_repository = repository.clone();
        let task_executor = executor.clone();
        let task_gate = gate.clone();
        let task_clock = clock.clone();
        let task_next_run_id = Arc::new(AtomicU64::new(1));
        let task_run_counter = task_next_run_id.clone();
        let join = handle.spawn(async move {
            let mut recovered = false;
            loop {
                if let Some(repository) = repository_clone(&task_repository) {
                    if !recovered {
                        let _ = repository.recover_running_task_runs(&task_clock.now()).await;
                        recovered = true;
                    }
                    if task_gate.permits_execution() {
                        let _ = run_due_once(
                            &repository,
                            &task_executor,
                            &task_gate,
                            &task_clock,
                            &task_cancellation,
                            &task_run_counter,
                        )
                        .await;
                    }
                }
                tokio::select! {
                    _ = task_cancellation.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                }
            }
        });
        Self {
            repository,
            executor,
            clock,
            gate,
            cancellation,
            join: Arc::new(Mutex::new(Some(join))),
            next_run_id: task_next_run_id,
        }
    }

    pub fn repository(&self) -> Option<R> {
        repository_clone(&self.repository)
    }

    pub async fn run_now(&self, task_id: &TaskId) -> Result<bool, PortError> {
        if !self.gate.permits_execution() {
            return Err(PortError::Conflict);
        }
        let Some(repository) = self.repository() else {
            return Err(PortError::Transient);
        };
        let now = self.clock.now();
        let run_id = self.next_run_id();
        let Some(task) = repository
            .list_tasks()
            .await?
            .into_iter()
            .find(|task| &task.id == task_id && task.state == ScheduledTaskState::Enabled)
        else {
            return Ok(false);
        };
        let next_due = task.next_due_at.as_ref().and_then(|due| {
            if due <= &now { next_occurrence(&task.schedule, due, &now) } else { Some(due.clone()) }
        });
        let next_state = if matches!(task.schedule, TaskSchedule::OneTime { .. }) {
            ScheduledTaskState::Disabled
        } else {
            ScheduledTaskState::Enabled
        };
        let Some(claim) = repository
            .claim_task_now(task_id, &now, &run_id, next_due.as_ref(), next_state)
            .await?
        else {
            return Ok(false);
        };
        let result = execute_claim(
            &repository,
            &self.executor,
            &self.gate,
            &self.cancellation,
            &self.clock,
            claim,
        )
        .await;
        result.map(|_| true).map_err(|_| PortError::Internal)
    }

    pub async fn shutdown(&self) {
        self.cancellation.cancel();
        let join = self.join.lock().ok().and_then(|mut join| join.take());
        if let Some(join) = join {
            let _ = join.await;
        }
    }

    fn next_run_id(&self) -> TaskRunId {
        TaskRunId::new(format!(
            "scheduler-run-{}",
            self.next_run_id.fetch_add(1, Ordering::Relaxed)
        ))
        .expect("scheduler run identifier is valid")
    }
}

fn repository_clone<R: Clone>(slot: &RepositorySlot<R>) -> Option<R> {
    slot.lock().ok()?.clone()
}

async fn run_due_once<R, E, C>(
    repository: &R,
    executor: &Arc<E>,
    gate: &Arc<AutomationGate>,
    clock: &Arc<C>,
    cancellation: &CancellationToken,
    counter: &Arc<AtomicU64>,
) -> Result<(), PortError>
where
    R: TaskRepository,
    E: TaskActionExecutor + 'static,
    C: SchedulerClock + 'static,
{
    let now = clock.now();
    let tasks = repository.list_tasks().await?;
    let Some(task) = tasks.into_iter().find(|task| {
        task.state == ScheduledTaskState::Enabled
            && task.next_due_at.as_ref().is_some_and(|due| due <= &now)
    }) else {
        return Ok(());
    };
    let next_due =
        task.next_due_at.as_ref().and_then(|due| next_occurrence(&task.schedule, due, &now));
    let next_state = if matches!(task.schedule, TaskSchedule::OneTime { .. }) {
        ScheduledTaskState::Disabled
    } else {
        ScheduledTaskState::Enabled
    };
    let run_id =
        TaskRunId::new(format!("scheduler-run-{}", counter.fetch_add(1, Ordering::Relaxed)))
            .expect("scheduler run identifier is valid");
    let Some(claim) =
        repository.claim_due_task(&now, &run_id, next_due.as_ref(), next_state).await?
    else {
        return Ok(());
    };
    execute_claim(repository, executor, gate, cancellation, clock, claim).await
}

async fn execute_claim<R, E, C>(
    repository: &R,
    executor: &Arc<E>,
    gate: &Arc<AutomationGate>,
    cancellation: &CancellationToken,
    clock: &Arc<C>,
    claim: wall_e_core::TaskClaim,
) -> Result<(), PortError>
where
    R: TaskRepository,
    E: TaskActionExecutor + 'static,
    C: SchedulerClock + 'static,
{
    let result = if cancellation.is_cancelled() || !gate.permits_execution() {
        Err(TaskExecutionError::Cancelled)
    } else {
        executor.execute(&claim.task.id, &claim.task.action, cancellation).await
    };
    let now = match &result {
        Ok(()) => TaskRunState::Succeeded,
        Err(TaskExecutionError::Cancelled | TaskExecutionError::PermissionDenied) => {
            TaskRunState::Cancelled
        }
        Err(TaskExecutionError::Failed | TaskExecutionError::FailedWith(_)) => TaskRunState::Failed,
    };
    let error = result.as_ref().err().map(ToString::to_string);
    let completed_at = clock.now();
    repository.complete_task_run(&claim.run_id, now, &completed_at, error.as_deref()).await
}

fn next_occurrence(
    schedule: &TaskSchedule,
    current: &UtcTimestamp,
    now: &UtcTimestamp,
) -> Option<UtcTimestamp> {
    let current = OffsetDateTime::parse(current.as_str(), &Rfc3339).ok()?;
    let now = OffsetDateTime::parse(now.as_str(), &Rfc3339).ok()?;
    let next = match schedule {
        TaskSchedule::OneTime { .. } => return None,
        TaskSchedule::Interval { seconds } => {
            let interval = CalendarDuration::seconds(i64::try_from(*seconds).ok()?);
            let elapsed = now - current;
            let steps = (elapsed.whole_seconds().max(0) / interval.whole_seconds()) + 1;
            current + CalendarDuration::seconds(interval.whole_seconds().saturating_mul(steps))
        }
        TaskSchedule::Daily { .. } => advance_by_days(current, now, 1),
        TaskSchedule::Weekly { .. } => advance_by_days(current, now, 7),
    };
    UtcTimestamp::parse(&next.format(&Rfc3339).ok()?).ok()
}

fn advance_by_days(mut current: OffsetDateTime, now: OffsetDateTime, days: i64) -> OffsetDateTime {
    let step = CalendarDuration::days(days);
    while current <= now {
        current += step;
    }
    current
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use wall_e_core::{ScheduledTask, TaskAction, TaskRepository, TaskSchedule, TimeZoneId};
    use wall_e_storage::SqliteStore;

    struct FixedClock(UtcTimestamp);

    impl SchedulerClock for FixedClock {
        fn now(&self) -> UtcTimestamp {
            self.0.clone()
        }
    }

    struct CountingExecutor(Arc<AtomicUsize>);

    #[async_trait]
    impl TaskActionExecutor for CountingExecutor {
        async fn execute(
            &self,
            _task_id: &TaskId,
            _action: &TaskAction,
            cancellation: &CancellationToken,
        ) -> Result<(), TaskExecutionError> {
            if cancellation.is_cancelled() {
                return Err(TaskExecutionError::Cancelled);
            }
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    }

    fn synthetic_task() -> ScheduledTask {
        let timestamp = UtcTimestamp::parse("2026-12-06T00:00:00Z").unwrap();
        ScheduledTask {
            id: TaskId::new("task-runtime").unwrap(),
            name: "Synthetic runtime task".to_owned(),
            schedule: TaskSchedule::OneTime { at: timestamp.clone() },
            action: TaskAction::Notification {
                title: "Synthetic".to_owned(),
                body: "Fixture".to_owned(),
            },
            state: ScheduledTaskState::Enabled,
            timezone: TimeZoneId::new("Asia/Tashkent").unwrap(),
            next_due_at: Some(timestamp.clone()),
            revision: 0,
            created_at: timestamp.clone(),
            updated_at: timestamp,
        }
    }

    #[test]
    fn recurring_intervals_skip_missed_occurrences_without_replay() {
        let current = UtcTimestamp::parse("2026-12-06T00:00:00Z").unwrap();
        let now = UtcTimestamp::parse("2026-12-06T00:05:01Z").unwrap();
        let next =
            next_occurrence(&TaskSchedule::Interval { seconds: 60 }, &current, &now).unwrap();
        assert_eq!(next.as_str(), "2026-12-06T00:06:00Z");
    }

    #[test]
    fn one_time_tasks_do_not_schedule_a_second_occurrence() {
        let current = UtcTimestamp::parse("2026-12-06T00:00:00Z").unwrap();
        let now = UtcTimestamp::parse("2026-12-06T00:01:00Z").unwrap();
        assert!(
            next_occurrence(&TaskSchedule::OneTime { at: current.clone() }, &current, &now)
                .is_none()
        );
    }

    #[tokio::test]
    async fn due_execution_is_once_and_cancellation_is_observed() {
        let store = SqliteStore::connect_in_memory().await.unwrap();
        let repository = store.repositories();
        repository.create_task(&synthetic_task()).await.unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let executor = Arc::new(CountingExecutor(count.clone()));
        let gate = Arc::new(AutomationGate::default());
        let clock = Arc::new(FixedClock(UtcTimestamp::parse("2026-12-06T00:00:01Z").unwrap()));
        let cancellation = CancellationToken::new();
        let counter = Arc::new(AtomicU64::new(1));

        run_due_once(&repository, &executor, &gate, &clock, &cancellation, &counter).await.unwrap();
        run_due_once(&repository, &executor, &gate, &clock, &cancellation, &counter).await.unwrap();
        assert_eq!(count.load(Ordering::Relaxed), 1);

        let store = SqliteStore::connect_in_memory().await.unwrap();
        let repository = store.repositories();
        repository.create_task(&synthetic_task()).await.unwrap();
        cancellation.cancel();
        run_due_once(&repository, &executor, &gate, &clock, &cancellation, &counter).await.unwrap();
        assert_eq!(count.load(Ordering::Relaxed), 1);
    }
}
