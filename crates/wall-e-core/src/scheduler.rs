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
    Notification {
        title: String,
        body: String,
    },
    AiPrompt {
        prompt: String,
    },
    SyntheticMessenger {
        account_id: AccountId,
        chat_id: ChatId,
        body: String,
    },
    /// Starts a conversation task (ADR-0034): at the scheduled time an AI
    /// agent writes to one Telegram person about `goal` and keeps the
    /// conversation going within the limits below.
    TelegramMission {
        account_id: AccountId,
        /// TDLib chat ID of a one-to-one chat (positive).
        chat_id: String,
        chat_title: String,
        /// What the owner wants to achieve or discuss.
        goal: String,
        /// Exact first message; empty lets the AI write it from the goal.
        #[serde(default)]
        opening: String,
        /// AI messages per run, the opening included.
        max_messages: u8,
        /// The run ends on its own after this many hours.
        duration_hours: u16,
        /// One follow-up after this many silent hours; 0 turns it off.
        nudge_hours: u16,
    },
    /// A check-in round (ADR-0037): tells a fixed set of people what work to
    /// do, checks later who answered, and reminds only those who did not.
    TelegramCheckIn {
        account_id: AccountId,
        delivery: CheckInDelivery,
        recipients: Vec<CheckInRecipient>,
        /// What the work is; the AI writes the message from it.
        goal: String,
        /// Exact message to send instead of an AI-written one; may be empty.
        #[serde(default)]
        message: String,
        /// Minutes after sending when answers are first checked.
        check_after_minutes: u16,
        /// Reminders to people who have not answered (0..3).
        reminders: u8,
        /// Minutes between reminders.
        reminder_interval_minutes: u16,
        #[serde(default)]
        answer_rule: CheckInAnswerRule,
        /// The round closes and is reported after this many hours.
        close_after_hours: u8,
    },
}

/// Where a check-in is delivered (ADR-0037).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum CheckInDelivery {
    /// One post in a group the owner administers, mentioning the recipients.
    Group { chat_id: String, chat_title: String },
    /// A message in each recipient's existing one-to-one chat.
    Direct,
}

/// One person a check-in is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckInRecipient {
    /// Telegram user ID; for `Direct` it is also the one-to-one chat ID.
    pub user_id: i64,
    pub name: String,
}

/// What counts as an answer (ADR-0037).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckInAnswerRule {
    /// A reply to the check-in, or (in a group) a message mentioning the
    /// owner; in a one-to-one chat any message after the check-in.
    #[default]
    ReplyOrMessage,
    /// Only a reply to one of the check-in's messages.
    ReplyOnly,
}

pub const MAX_CHECK_IN_RECIPIENTS: usize = 50;
pub const MAX_CHECK_IN_GOAL: usize = 2_000;
pub const MAX_CHECK_IN_MESSAGE: usize = 2_000;
pub const MAX_CHECK_IN_REMINDERS: u8 = 3;
pub const MAX_CHECK_IN_NAME: usize = 128;

pub const MAX_MISSION_GOAL: usize = 2_000;
pub const MAX_MISSION_OPENING: usize = 1_000;
pub const MAX_MISSION_MESSAGES: u8 = 30;
pub const MAX_MISSION_HOURS: u16 = 168;
pub const MAX_MISSION_NUDGE_HOURS: u16 = 72;

fn invalid(kind: &'static str, reason: &'static str) -> DomainError {
    DomainError::InvalidValue { kind, reason }
}

/// Validates a `TelegramCheckIn` action (ADR-0037); other actions pass.
fn validate_check_in(action: &TaskAction) -> DomainResult<()> {
    let TaskAction::TelegramCheckIn {
        delivery,
        recipients,
        goal,
        message,
        check_after_minutes,
        reminders,
        reminder_interval_minutes,
        close_after_hours,
        ..
    } = action
    else {
        return Ok(());
    };
    let (check_after_minutes, reminders, reminder_interval_minutes, close_after_hours) =
        (*check_after_minutes, *reminders, *reminder_interval_minutes, *close_after_hours);
    if let CheckInDelivery::Group { chat_id, chat_title } = delivery {
        if !chat_id.parse::<i64>().is_ok_and(|id| id < 0) {
            return Err(invalid("check-in group", "must be a Telegram group"));
        }
        validate_text("check-in group title", chat_title, MAX_TASK_NAME)?;
    }
    if recipients.is_empty() || recipients.len() > MAX_CHECK_IN_RECIPIENTS {
        return Err(invalid("check-in recipients", "must be between 1 and 50 people"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for recipient in recipients {
        if recipient.user_id <= 0 || !seen.insert(recipient.user_id) {
            return Err(invalid("check-in recipient", "must be a distinct Telegram user"));
        }
        validate_text("check-in recipient name", &recipient.name, MAX_CHECK_IN_NAME)?;
    }
    validate_multiline("check-in goal", goal, MAX_CHECK_IN_GOAL, false)?;
    validate_multiline("check-in message", message, MAX_CHECK_IN_MESSAGE, true)?;
    if !(15..=1_440).contains(&check_after_minutes) {
        return Err(invalid("check-in check time", "must be between 15 and 1440 minutes"));
    }
    if reminders > MAX_CHECK_IN_REMINDERS {
        return Err(invalid("check-in reminders", "must be between 0 and 3"));
    }
    if !(15..=1_440).contains(&reminder_interval_minutes) {
        return Err(invalid("check-in reminder interval", "must be between 15 and 1440 minutes"));
    }
    if !(1..=24).contains(&close_after_hours) {
        return Err(invalid("check-in duration", "must be between 1 and 24 hours"));
    }
    // The first reminder goes at the check time, the others one interval
    // apart; all of them must happen before the round closes.
    let last = u32::from(check_after_minutes)
        + u32::from(reminders.saturating_sub(1)) * u32::from(reminder_interval_minutes);
    if last >= u32::from(close_after_hours) * 60 {
        return Err(invalid(
            "check-in timing",
            "the check and every reminder must come before the round closes",
        ));
    }
    Ok(())
}

impl TaskAction {
    pub fn validate(&self) -> DomainResult<()> {
        match self {
            Self::TelegramCheckIn { .. } => validate_check_in(self),
            Self::Notification { title, body } => {
                validate_text("notification title", title, MAX_TASK_NAME)?;
                validate_text("notification body", body, MAX_TASK_TEXT)
            }
            Self::AiPrompt { prompt } => validate_text("AI prompt", prompt, MAX_AI_PROMPT),
            Self::SyntheticMessenger { body, .. } => {
                validate_text("synthetic message body", body, MAX_TASK_TEXT)
            }
            Self::TelegramMission {
                chat_id,
                chat_title,
                goal,
                opening,
                max_messages,
                duration_hours,
                nudge_hours,
                ..
            } => {
                if !chat_id.parse::<i64>().is_ok_and(|id| id > 0) {
                    return Err(DomainError::InvalidValue {
                        kind: "conversation task chat",
                        reason: "must be a one-to-one Telegram chat",
                    });
                }
                validate_text("conversation task chat title", chat_title, MAX_TASK_NAME)?;
                validate_multiline("conversation task goal", goal, MAX_MISSION_GOAL, false)?;
                validate_multiline(
                    "conversation task opening",
                    opening,
                    MAX_MISSION_OPENING,
                    true,
                )?;
                if !(1..=MAX_MISSION_MESSAGES).contains(max_messages) {
                    return Err(DomainError::InvalidValue {
                        kind: "conversation task messages",
                        reason: "must be between 1 and 30",
                    });
                }
                if !(1..=MAX_MISSION_HOURS).contains(duration_hours) {
                    return Err(DomainError::InvalidValue {
                        kind: "conversation task duration",
                        reason: "must be between 1 and 168 hours",
                    });
                }
                if *nudge_hours > MAX_MISSION_NUDGE_HOURS
                    || (*nudge_hours > 0 && nudge_hours >= duration_hours)
                {
                    return Err(DomainError::InvalidValue {
                        kind: "conversation task follow-up",
                        reason: "must be 0 (off) or 1..72 hours and shorter than the duration",
                    });
                }
                Ok(())
            }
        }
    }
}

/// Like `validate_text`, but line breaks and tabs are allowed.
fn validate_multiline(
    kind: &'static str,
    value: &str,
    max_chars: usize,
    may_be_empty: bool,
) -> DomainResult<()> {
    if (!may_be_empty && value.trim().is_empty())
        || value.chars().count() > max_chars
        || value.chars().any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(DomainError::InvalidValue {
            kind,
            reason: "must be bounded and free of control characters other than line breaks",
        });
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn mission() -> TaskAction {
        TaskAction::TelegramMission {
            account_id: AccountId::new("telegram-a").unwrap(),
            chat_id: "42".to_owned(),
            chat_title: "Aziz".to_owned(),
            goal: "Sayt dizayni qachon tayyor bo'lishini bil.\nMuddatni kelish.".to_owned(),
            opening: String::new(),
            max_messages: 10,
            duration_hours: 72,
            nudge_hours: 24,
        }
    }

    fn with(change: impl FnOnce(&mut TaskAction)) -> TaskAction {
        let mut action = mission();
        change(&mut action);
        action
    }

    #[test]
    fn conversation_tasks_are_validated() {
        assert!(mission().validate().is_ok());
        let set = |f: fn(&mut String, &mut String, &mut u8, &mut u16, &mut u16)| {
            with(|action| {
                if let TaskAction::TelegramMission {
                    chat_id,
                    goal,
                    max_messages,
                    duration_hours,
                    nudge_hours,
                    ..
                } = action
                {
                    f(chat_id, goal, max_messages, duration_hours, nudge_hours);
                }
            })
            .validate()
        };
        assert!(set(|chat, _, _, _, _| *chat = "-100".to_owned()).is_err(), "groups");
        assert!(set(|chat, _, _, _, _| *chat = "abc".to_owned()).is_err());
        assert!(set(|_, goal, _, _, _| *goal = "  ".to_owned()).is_err());
        assert!(set(|_, goal, _, _, _| *goal = "a\u{0007}".to_owned()).is_err());
        assert!(set(|_, goal, _, _, _| *goal = "x".repeat(MAX_MISSION_GOAL + 1)).is_err());
        assert!(set(|_, _, max, _, _| *max = 0).is_err());
        assert!(set(|_, _, max, _, _| *max = 31).is_err());
        assert!(set(|_, _, _, hours, _| *hours = 169).is_err());
        assert!(
            set(|_, _, _, hours, nudge| {
                *hours = 24;
                *nudge = 24;
            })
            .is_err()
        );
        assert!(set(|_, _, _, _, nudge| *nudge = 0).is_ok(), "follow-up off");
        let opening = with(|action| {
            if let TaskAction::TelegramMission { opening, .. } = action {
                *opening = "Salom!\nQalaysan?".to_owned();
            }
        });
        assert!(opening.validate().is_ok());
    }

    fn check_in() -> TaskAction {
        TaskAction::TelegramCheckIn {
            account_id: AccountId::new("telegram-a").unwrap(),
            delivery: CheckInDelivery::Group {
                chat_id: "-100500".to_owned(),
                chat_title: "Jamoa".to_owned(),
            },
            recipients: vec![
                CheckInRecipient { user_id: 11, name: "Aziz".to_owned() },
                CheckInRecipient { user_id: 12, name: "Dilnoza".to_owned() },
            ],
            goal: "Bugungi hisobotni yuboring.".to_owned(),
            message: String::new(),
            check_after_minutes: 180,
            reminders: 2,
            reminder_interval_minutes: 120,
            answer_rule: CheckInAnswerRule::ReplyOrMessage,
            close_after_hours: 20,
        }
    }

    fn check_in_with(change: impl FnOnce(&mut TaskAction)) -> DomainResult<()> {
        let mut action = check_in();
        change(&mut action);
        action.validate()
    }

    #[test]
    fn check_ins_are_validated() {
        assert!(check_in().validate().is_ok());
        let set = |f: fn(
            &mut CheckInDelivery,
            &mut Vec<CheckInRecipient>,
            &mut u16,
            &mut u8,
            &mut u16,
            &mut u8,
        )| {
            check_in_with(|action| {
                if let TaskAction::TelegramCheckIn {
                    delivery,
                    recipients,
                    check_after_minutes,
                    reminders,
                    reminder_interval_minutes,
                    close_after_hours,
                    ..
                } = action
                {
                    f(
                        delivery,
                        recipients,
                        check_after_minutes,
                        reminders,
                        reminder_interval_minutes,
                        close_after_hours,
                    );
                }
            })
        };
        assert!(
            set(|d, _, _, _, _, _| {
                *d = CheckInDelivery::Group { chat_id: "42".to_owned(), chat_title: "x".to_owned() }
            })
            .is_err(),
            "a one-to-one chat is not a group"
        );
        assert!(set(|d, _, _, _, _, _| *d = CheckInDelivery::Direct).is_ok());
        assert!(set(|_, r, _, _, _, _| r.clear()).is_err());
        assert!(
            set(|_, r, _, _, _, _| {
                *r = (1..=51).map(|id| CheckInRecipient { user_id: id, name: "x".into() }).collect()
            })
            .is_err()
        );
        assert!(set(|_, r, _, _, _, _| r[1].user_id = 11).is_err(), "duplicates");
        assert!(set(|_, r, _, _, _, _| r[0].user_id = -5).is_err());
        assert!(set(|_, r, _, _, _, _| r[0].name = " ".into()).is_err());
        assert!(set(|_, _, check, _, _, _| *check = 14).is_err());
        assert!(set(|_, _, _, reminders, _, _| *reminders = 4).is_err());
        assert!(set(|_, _, _, reminders, _, _| *reminders = 0).is_ok());
        assert!(set(|_, _, _, _, interval, _| *interval = 10).is_err());
        assert!(set(|_, _, _, _, _, close| *close = 25).is_err());
        // 180 + 120 = 300 minutes: the second reminder needs more than 5 h.
        assert!(set(|_, _, _, _, _, close| *close = 5).is_err());
        assert!(set(|_, _, _, _, _, close| *close = 6).is_ok());
        assert!(
            check_in_with(|action| {
                if let TaskAction::TelegramCheckIn { goal, .. } = action {
                    goal.clear();
                }
            })
            .is_err()
        );
    }

    #[test]
    fn check_ins_round_trip_with_defaults() {
        let json = serde_json::to_string(&check_in()).unwrap();
        assert!(json.contains(r#""type":"telegram_check_in""#));
        assert_eq!(serde_json::from_str::<TaskAction>(&json).unwrap(), check_in());
        let minimal = r#"{"type":"telegram_check_in","account_id":"telegram-a",
            "delivery":{"type":"direct"},"recipients":[{"user_id":7,"name":"A"}],
            "goal":"x","check_after_minutes":60,"reminders":1,
            "reminder_interval_minutes":60,"close_after_hours":4}"#;
        let action: TaskAction = serde_json::from_str(minimal).unwrap();
        assert!(matches!(
            action,
            TaskAction::TelegramCheckIn { answer_rule: CheckInAnswerRule::ReplyOrMessage, ref message, .. }
                if message.is_empty()
        ));
        assert!(action.validate().is_ok());
    }

    #[test]
    fn older_conversation_tasks_without_opening_still_load() {
        let json = r#"{"type":"telegram_mission","account_id":"telegram-a","chat_id":"42",
            "chat_title":"Aziz","goal":"Salom","max_messages":3,"duration_hours":5,"nudge_hours":0}"#;
        let action: TaskAction = serde_json::from_str(json).unwrap();
        assert!(
            matches!(action, TaskAction::TelegramMission { ref opening, .. } if opening.is_empty())
        );
    }
}
