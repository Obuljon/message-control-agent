use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::ids::{AccountId, ChatId, TaskId, TaskRunId};
use crate::value_objects::{TimeZoneId, UtcTimestamp};
use crate::{DomainError, DomainResult, PortResult};

const MAX_TASK_NAME: usize = 256;
const MAX_TASK_TEXT: usize = 8_192;
const MAX_AI_PROMPT: usize = 64_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum TaskSchedule {
    OneTime { at: UtcTimestamp },
    Interval { seconds: u64 },
    Daily { hour: u8, minute: u8 },
    Weekly { weekday: u8, hour: u8, minute: u8 },
}

impl TaskSchedule {
    pub fn validate(&self) -> DomainResult<()> {
        match self {
            Self::OneTime { .. } => Ok(()),
            Self::Interval { seconds } if (1..=31_536_000).contains(seconds) => Ok(()),
            Self::Interval { .. } => Err(DomainError::InvalidValue {
                kind: "task interval",
                reason: "must be between 1 second and 365 days",
            }),
            Self::Daily { hour, minute } if *hour < 24 && *minute < 60 => Ok(()),
            Self::Weekly { weekday, hour, minute }
                if (1..=7).contains(weekday) && *hour < 24 && *minute < 60 =>
            {
                Ok(())
            }
            Self::Daily { .. } | Self::Weekly { .. } => Err(DomainError::InvalidValue {
                kind: "task local time",
                reason: "hour must be 0..23 and minute must be 0..59",
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum TaskAction {
    Notification { title: String, body: String },
    AiPrompt { prompt: String },
    SyntheticMessenger { account_id: AccountId, chat_id: ChatId, body: String },
}

impl TaskAction {
    pub fn validate(&self) -> DomainResult<()> {
        match self {
            Self::Notification { title, body } => {
                validate_text("notification title", title, MAX_TASK_NAME)?;
                validate_text("notification body", body, MAX_TASK_TEXT)
            }
            Self::AiPrompt { prompt } => validate_text("AI prompt", prompt, MAX_AI_PROMPT),
            Self::SyntheticMessenger { body, .. } => {
                validate_text("synthetic message body", body, MAX_TASK_TEXT)
            }
        }
    }
}

fn validate_text(kind: &'static str, value: &str, max_chars: usize) -> DomainResult<()> {
    if value.trim().is_empty()
        || value.chars().count() > max_chars
        || value.chars().any(char::is_control)
    {
        return Err(DomainError::InvalidValue {
            kind,
            reason: "must be non-empty, bounded and free of control characters",
        });
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduledTaskState {
    Enabled,
    Disabled,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskRunState {
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledTask {
    pub id: TaskId,
    pub name: String,
    pub schedule: TaskSchedule,
    pub action: TaskAction,
    pub state: ScheduledTaskState,
    pub timezone: TimeZoneId,
    pub next_due_at: Option<UtcTimestamp>,
    pub revision: u64,
    pub created_at: UtcTimestamp,
    pub updated_at: UtcTimestamp,
}

impl ScheduledTask {
    pub fn validate(&self) -> DomainResult<()> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > MAX_TASK_NAME
            || self.name.chars().any(char::is_control)
        {
            return Err(DomainError::InvalidValue {
                kind: "task name",
                reason: "must be non-empty, bounded and free of control characters",
            });
        }
        self.schedule.validate()?;
        self.action.validate()?;
        TimeZoneId::new(self.timezone.as_str().to_owned())?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRunRecord {
    pub id: TaskRunId,
    pub task_id: TaskId,
    pub scheduled_at: UtcTimestamp,
    pub started_at: UtcTimestamp,
    pub completed_at: Option<UtcTimestamp>,
    pub state: TaskRunState,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskClaim {
    pub task: ScheduledTask,
    pub run_id: TaskRunId,
    pub scheduled_at: UtcTimestamp,
}

#[async_trait]
pub trait TaskRepository: Send + Sync {
    async fn create_task(&self, task: &ScheduledTask) -> PortResult<()>;
    async fn update_task(&self, task: &ScheduledTask, expected_revision: u64) -> PortResult<()>;
    async fn delete_task(&self, task_id: &TaskId) -> PortResult<()>;
    async fn set_task_state(
        &self,
        task_id: &TaskId,
        state: ScheduledTaskState,
        updated_at: &UtcTimestamp,
    ) -> PortResult<()>;
    async fn list_tasks(&self) -> PortResult<Vec<ScheduledTask>>;
    async fn list_task_runs(&self, task_id: &TaskId) -> PortResult<Vec<TaskRunRecord>>;
    async fn claim_due_task(
        &self,
        now: &UtcTimestamp,
        run_id: &TaskRunId,
        next_due_at: Option<&UtcTimestamp>,
        next_state: ScheduledTaskState,
    ) -> PortResult<Option<TaskClaim>>;
    async fn claim_task_now(
        &self,
        task_id: &TaskId,
        now: &UtcTimestamp,
        run_id: &TaskRunId,
        next_due_at: Option<&UtcTimestamp>,
        next_state: ScheduledTaskState,
    ) -> PortResult<Option<TaskClaim>>;
    async fn complete_task_run(
        &self,
        run_id: &TaskRunId,
        state: TaskRunState,
        completed_at: &UtcTimestamp,
        error: Option<&str>,
    ) -> PortResult<()>;
    async fn recover_running_task_runs(&self, recovered_at: &UtcTimestamp) -> PortResult<u64>;
}
