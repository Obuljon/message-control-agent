//! History of assistant commands (ADR-0039 point 7). Every executed or
//! declined command is one row in the existing SQLCipher `audit_events`
//! table: command name, risk, target IDs, result and time. Message texts,
//! notes and secrets are never written here. Rows older than 30 days are
//! removed on every write.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Manager};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use wall_e_core::models::AuditEvent;
use wall_e_core::ports::AuditRepository;
use wall_e_core::value_objects::UtcTimestamp;
use wall_e_core::{AccountId, AuditEventId, RemoteId};

use super::commands::Risk;
use crate::AppRuntime;

const PREFIX: &str = "assistant.";
const KEEP_DAYS: i64 = 30;
const MAX_LISTED: u32 = 200;
const MAX_IDS: usize = 8;

/// What a command acted on: IDs only.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) account: Option<String>,
    /// Remote Telegram chat ID.
    pub(super) chat: Option<String>,
    /// Task, connection or other IDs.
    pub(super) ids: Vec<String>,
}

impl Target {
    pub(super) fn chat(account: &str, chat: &str) -> Self {
        Self { account: Some(account.to_owned()), chat: Some(chat.to_owned()), ids: Vec::new() }
    }

    pub(super) fn ids(ids: &[&str]) -> Self {
        Self { ids: ids.iter().map(|id| (*id).to_owned()).collect(), ..Self::default() }
    }
}

/// How a command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ended {
    Done,
    Failed,
    Cancelled,
    Expired,
}

impl Ended {
    fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
        }
    }
}

pub(super) fn risk_name(risk: Risk) -> &'static str {
    match risk {
        Risk::Read => "read",
        Risk::Reversible => "reversible",
        Risk::People => "people",
        Risk::Destructive => "destructive",
        Risk::Secret => "secret",
        Risk::Local => "local",
    }
}

fn clean_id(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'))
        .take(80)
        .collect()
}

/// The `reason` column: `risk=<risk>; target=<id,id>`.
fn reason(risk: Risk, target: &Target, chat_in_reason: bool) -> String {
    let mut ids: Vec<String> = target.ids.iter().take(MAX_IDS).map(|id| clean_id(id)).collect();
    if chat_in_reason && let Some(chat) = &target.chat {
        ids.insert(0, format!("chat:{}", clean_id(chat)));
    }
    if ids.is_empty() {
        format!("risk={}", risk_name(risk))
    } else {
        format!("risk={}; target={}", risk_name(risk), ids.join(","))
    }
}

fn parse_reason(reason: &str) -> (String, String) {
    let mut risk = String::new();
    let mut target = String::new();
    for part in reason.split("; ") {
        if let Some(value) = part.strip_prefix("risk=") {
            risk = value.to_owned();
        } else if let Some(value) = part.strip_prefix("target=") {
            target = value.to_owned();
        }
    }
    (risk, target)
}

fn timestamp(at: OffsetDateTime) -> Option<UtcTimestamp> {
    // Whole seconds, so rows sort and compare as text.
    let at = at.replace_nanosecond(0).ok()?;
    UtcTimestamp::parse(&at.format(&Rfc3339).ok()?).ok()
}

fn new_id() -> Option<AuditEventId> {
    let mut bytes = [0_u8; 12];
    getrandom::fill(&mut bytes).ok()?;
    AuditEventId::new(format!("assistant-{}", hex::encode(bytes))).ok()
}

fn repositories(app: &AppHandle) -> Option<wall_e_storage::SqliteRepositories> {
    crate::telegram_repositories(&app.state::<Mutex<AppRuntime>>()).ok()
}

/// Writes one row. Never fails the command: storage problems are only
/// logged without details.
pub(super) async fn record(
    app: &AppHandle,
    command: &str,
    risk: Risk,
    target: &Target,
    result: Ended,
) {
    let Some(repositories) = repositories(app) else { return };
    let now = OffsetDateTime::now_utc();
    let (Some(id), Some(created_at)) = (new_id(), timestamp(now)) else { return };
    let account = target.account.as_ref().and_then(|id| AccountId::new(id.clone()).ok());
    let chat = match (&account, &target.chat) {
        (Some(account), Some(chat)) => RemoteId::new(chat.clone())
            .ok()
            .and_then(|remote| crate::telegram_chat_id(account, &remote).ok()),
        _ => None,
    };
    let event = AuditEvent {
        id,
        account_id: account.clone(),
        chat_id: chat.clone(),
        action: format!("{PREFIX}{command}"),
        decision: result.as_str().to_owned(),
        reason: Some(reason(risk, target, false)),
        created_at,
    };
    let written = if repositories.append(&event).await.is_ok() {
        true
    } else if chat.is_some() {
        // The chat row may be gone; keep the row with its ID in the text.
        let Some(id) = new_id() else { return };
        let event =
            AuditEvent { id, chat_id: None, reason: Some(reason(risk, target, true)), ..event };
        repositories.append(&event).await.is_ok()
    } else {
        false
    };
    if !written {
        eprintln!("WALL-E: an assistant history row could not be written");
    }
    if let Some(before) = timestamp(now - time::Duration::days(KEEP_DAYS)) {
        let _ = repositories.prune_audit_events(PREFIX, before.as_str()).await;
    }
}

/// One row of the History tab.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct HistoryRow {
    id: String,
    /// RFC 3339 UTC; the window shows it in local time.
    at: String,
    command: String,
    risk: String,
    /// The chat title while the chat exists, else IDs.
    target: String,
    result: String,
}

fn history_row(row: wall_e_storage::StoredAuditEvent) -> HistoryRow {
    let (risk, ids) = parse_reason(row.reason.as_deref().unwrap_or_default());
    let target = match row.chat_title {
        Some(title) if ids.is_empty() => title,
        Some(title) => format!("{title} · {ids}"),
        None => ids,
    };
    HistoryRow {
        id: row.id,
        at: row.created_at,
        command: row.action.strip_prefix(PREFIX).unwrap_or(&row.action).to_owned(),
        risk,
        target,
        result: row.decision,
    }
}

/// The last 30 days, newest first.
pub(crate) async fn list(app: &AppHandle) -> Result<Vec<HistoryRow>, String> {
    let repositories =
        repositories(app).ok_or_else(|| "protected storage is unavailable".to_owned())?;
    let rows = repositories
        .list_audit_events(PREFIX, MAX_LISTED)
        .await
        .map_err(|_| "the history could not be read".to_owned())?;
    Ok(rows.into_iter().map(history_row).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_keeps_ids_only_and_reads_back() {
        let target = Target {
            account: Some("telegram-1".to_owned()),
            chat: Some("123".to_owned()),
            ids: vec!["task-ab'; DROP".to_owned()],
        };
        let text = reason(Risk::Destructive, &target, true);
        assert_eq!(text, "risk=destructive; target=chat:123,task-abDROP");
        assert_eq!(
            parse_reason(&text),
            ("destructive".to_owned(), "chat:123,task-abDROP".to_owned())
        );
        assert_eq!(reason(Risk::Local, &Target::default(), false), "risk=local");
    }

    #[test]
    fn rows_show_the_chat_title_while_it_exists() {
        let row = history_row(wall_e_storage::StoredAuditEvent {
            id: "assistant-1".to_owned(),
            action: "assistant.send".to_owned(),
            decision: "done".to_owned(),
            reason: Some("risk=people".to_owned()),
            created_at: "2026-12-14T10:00:00Z".to_owned(),
            chat_title: Some("Aziz".to_owned()),
        });
        assert_eq!(
            (row.command.as_str(), row.risk.as_str(), row.target.as_str()),
            ("send", "people", "Aziz")
        );
    }

    #[test]
    fn timestamps_have_whole_seconds() {
        let at = OffsetDateTime::from_unix_timestamp_nanos(1_765_000_000_123_456_789).unwrap();
        assert_eq!(timestamp(at).unwrap().as_str(), "2025-12-06T05:46:40Z");
    }
}
