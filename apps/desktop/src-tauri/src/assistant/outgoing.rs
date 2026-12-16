//! `/send` (ADR-0039 amendment 1, A): one owner-written message to one
//! existing chat. After the owner's Confirm the message is held for
//! [`HOLD_MS`] with a Cancel button, then sent once through the same Telegram
//! send path as the Chats page, behind the automation gate and the shared
//! rate limits (ADR-0027). Each confirmed message has a key; the state below
//! moves to `Sending` only once per key, so double clicks, retries and timers
//! cannot send it twice.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use wall_e_core::{AccountId, RemoteId};

use crate::AppRuntime;

/// How long a confirmed message waits for Cancel (owner default, 2026-12-14).
pub(super) const HOLD_MS: i64 = 10_000;
pub(super) const MAX_TEXT_CHARS: usize = 4_096;
/// Tells the window to read the assistant view again.
pub(crate) const ASSISTANT_EVENT: &str = "assistant-changed";

/// What the owner confirmed: exactly this text to exactly this chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SendDraft {
    pub(super) account: String,
    pub(super) chat: String,
    pub(super) title: String,
    pub(super) group: bool,
    pub(super) text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SendState {
    Held,
    Sending,
    Sent,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone)]
pub(super) struct Outgoing {
    pub(super) key: String,
    pub(super) draft: SendDraft,
    pub(super) due_ms: i64,
    pub(super) state: SendState,
    pub(super) reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct OutgoingView {
    key: String,
    title: String,
    group: bool,
    due_ms: i64,
    state: SendState,
    reason: Option<String>,
}

impl Outgoing {
    pub(super) fn new(key: String, draft: SendDraft, now_ms: i64) -> Self {
        Self { key, draft, due_ms: now_ms + HOLD_MS, state: SendState::Held, reason: None }
    }

    pub(super) fn view(&self) -> OutgoingView {
        OutgoingView {
            key: self.key.clone(),
            title: self.draft.title.clone(),
            group: self.draft.group,
            due_ms: self.due_ms,
            state: self.state,
            reason: self.reason.clone(),
        }
    }

    /// Still waiting or being sent: a new `/send` must wait.
    pub(super) fn is_active(&self) -> bool {
        matches!(self.state, SendState::Held | SendState::Sending)
    }

    /// Held → Sending once the hold is over. The draft to send, or None.
    pub(super) fn take_due(&mut self, key: &str, now_ms: i64) -> Option<SendDraft> {
        (self.key == key && self.state == SendState::Held && now_ms >= self.due_ms).then(|| {
            self.state = SendState::Sending;
            self.draft.clone()
        })
    }

    /// Held (or Failed) → Cancelled; true when it changed.
    pub(super) fn cancel(&mut self, key: &str) -> Result<bool, &'static str> {
        if self.key != key {
            return Err("this message is no longer current");
        }
        match self.state {
            SendState::Held | SendState::Failed => {
                self.state = SendState::Cancelled;
                Ok(true)
            }
            SendState::Cancelled => Ok(false),
            SendState::Sending | SendState::Sent => Err("the message is already being sent"),
        }
    }

    /// Failed → Sending with the same key.
    pub(super) fn retry(&mut self, key: &str) -> Option<SendDraft> {
        (self.key == key && self.state == SendState::Failed).then(|| {
            self.state = SendState::Sending;
            self.reason = None;
            self.draft.clone()
        })
    }

    /// Sending → Sent or Failed.
    pub(super) fn finish(&mut self, key: &str, result: Result<(), String>) -> bool {
        if self.key != key || self.state != SendState::Sending {
            return false;
        }
        match result {
            Ok(()) => self.state = SendState::Sent,
            Err(reason) => {
                self.state = SendState::Failed;
                self.reason = Some(reason);
            }
        }
        true
    }
}

/// Checks a text the owner wants sent verbatim.
pub(super) fn check_text(text: &str) -> Result<(), &'static str> {
    let count = text.chars().count();
    if count == 0 || count > MAX_TEXT_CHARS {
        return Err("message text must be between 1 and 4096 characters");
    }
    if text.chars().any(char::is_control) {
        return Err("message text cannot contain control characters");
    }
    Ok(())
}

pub(super) fn new_key() -> Result<String, String> {
    let mut bytes = [0_u8; 12];
    getrandom::fill(&mut bytes).map_err(|_| "a message key could not be generated".to_owned())?;
    Ok(format!("send-{}", hex::encode(bytes)))
}

/// Why nothing may be sent right now, if anything.
pub(super) fn blocked(app: &AppHandle) -> Option<&'static str> {
    let state = app.state::<Mutex<AppRuntime>>();
    let gate = state.lock().ok().map(|runtime| runtime.service.execution_gate());
    match gate {
        Some(gate) if gate.permits_execution() => None,
        Some(_) => Some("automation is paused or stopped; nothing is sent until you resume it"),
        None => Some("runtime state is unavailable"),
    }
}

/// The final checks and the send itself.
pub(super) async fn deliver(app: &AppHandle, draft: &SendDraft) -> Result<(), String> {
    if let Some(reason) = blocked(app) {
        return Err(reason.to_owned());
    }
    check_text(&draft.text).map_err(ToOwned::to_owned)?;
    let account =
        AccountId::new(draft.account.clone()).map_err(|_| "account is invalid".to_owned())?;
    let remote = RemoteId::new(draft.chat.clone()).map_err(|_| "chat is invalid".to_owned())?;
    let state = app.state::<Mutex<AppRuntime>>();
    let repositories = crate::telegram_repositories(&state)?;
    crate::ensure_telegram_chat_access(&repositories, &account, &remote).await?;
    // The shared rate limits of automatic replies (ADR-0027).
    let key = crate::ai_connections::TelegramAiAccess::chat_key(&draft.account, &draft.chat);
    app.state::<crate::telegram_auto_reply::AutoReplies>()
        .reserve(&key, crate::telegram_now_ms())
        .map_err(ToOwned::to_owned)?;
    crate::telegram_client_gate(&state)?
        .send_text(&account, &remote, &draft.text, None)
        .await
        .map_err(crate::map_telegram_transport_error)
}

pub(super) fn notify_window(app: &AppHandle) {
    let _ = app.emit(ASSISTANT_EVENT, ());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> SendDraft {
        SendDraft {
            account: "telegram-1".to_owned(),
            chat: "42".to_owned(),
            title: "Aziz".to_owned(),
            group: false,
            text: "Salom".to_owned(),
        }
    }

    #[test]
    fn a_held_message_is_taken_once_and_only_after_the_hold() {
        let mut outgoing = Outgoing::new("k1".to_owned(), draft(), 1_000);
        assert!(outgoing.take_due("k1", 1_000 + HOLD_MS - 1).is_none());
        assert!(outgoing.take_due("other", 1_000 + HOLD_MS).is_none());
        assert_eq!(outgoing.take_due("k1", 1_000 + HOLD_MS), Some(draft()));
        // A second timer or a double click finds it already sending.
        assert!(outgoing.take_due("k1", 1_000 + HOLD_MS + 5).is_none());
        assert!(outgoing.retry("k1").is_none());
        assert!(outgoing.cancel("k1").is_err());
        assert!(outgoing.finish("k1", Ok(())));
        assert_eq!(outgoing.state, SendState::Sent);
        assert!(outgoing.retry("k1").is_none());
        assert!(!outgoing.finish("k1", Ok(())));
    }

    #[test]
    fn cancel_stops_it_and_a_failure_can_be_retried_with_the_same_key() {
        let mut cancelled = Outgoing::new("k1".to_owned(), draft(), 0);
        assert_eq!(cancelled.cancel("k1"), Ok(true));
        assert_eq!(cancelled.cancel("k1"), Ok(false));
        assert!(cancelled.take_due("k1", HOLD_MS).is_none());
        assert!(!cancelled.is_active());

        let mut failed = Outgoing::new("k2".to_owned(), draft(), 0);
        assert!(failed.take_due("k2", HOLD_MS).is_some());
        assert!(failed.finish("k2", Err("network".to_owned())));
        assert_eq!(failed.view().reason.as_deref(), Some("network"));
        assert_eq!(failed.retry("k2"), Some(draft()));
        assert!(failed.retry("k2").is_none());
        assert!(failed.is_active());
    }

    #[test]
    fn verbatim_text_is_checked() {
        assert!(check_text("Salom").is_ok());
        assert!(check_text("").is_err());
        assert!(check_text("a\nb").is_err());
        assert!(check_text(&"x".repeat(MAX_TEXT_CHARS + 1)).is_err());
    }
}
