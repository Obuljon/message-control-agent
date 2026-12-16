//! Automatic Telegram replies written by AI on the owner's behalf (ADR-0027).
//!
//! Every reply requires, at the moment it is sent: owner-enabled Telegram AI
//! access, the auto-reply switch, the chat in auto mode, a direct (one-to-one)
//! chat, the runtime automation gate open (not paused, no emergency stop),
//! and the rate limits below. Replies wait for a quiet period after the last
//! incoming message and are skipped when the owner answered personally.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use wall_e_adapter_telegram::TelegramMessage;
use wall_e_core::models::ChatKind;
use wall_e_core::ports::ChatRepository;
use wall_e_core::{AccountId, RemoteId};

use crate::AppRuntime;
use crate::telegram_lifecycle::TelegramIncomingMessages;

pub(crate) const AUTO_REPLY_EVENT: &str = "telegram-auto-reply";

const MIN_INTERVAL_PER_CHAT_MS: i64 = 15_000;
const MAX_PER_CHAT_PER_HOUR: usize = 20;
const MAX_PER_HOUR: usize = 60;
const HOUR_MS: i64 = 3_600_000;
const MAX_LOG_ENTRIES: usize = 100;
const MAX_REPLY_CHARS: usize = 4_000;
/// Recent messages an automatic reply reads (ADR-0030).
pub(crate) const AUTO_REPLY_CONTEXT_MESSAGES: usize = 15;
/// Longest owner note about one chat's person (ADR-0030).
pub(crate) const MAX_CHAT_NOTE_CHARS: usize = 1_000;

/// Fixed rule for every automatic reply: keep the conversation going, never
/// decide for the owner (ADR-0030).
const NO_DECISIONS_RULE: &str = "\n\nYou keep the conversation going for the owner, but you never \
give a decisive answer on the owner's behalf. Do not agree to or refuse plans, meetings, dates or \
times; do not promise, commit, lend, pay, buy, sell or negotiate; do not share other people's \
personal details or contacts. What the owner wrote about themselves in the instructions below and \
the facts in the owner's answer list may be shared freely. When the other person \
needs a decision, reply warmly without deciding, for example that the owner will answer about it \
personally.";

/// Automatic replies may answer general knowledge questions; facts about the
/// owner still come only from the owner's own texts.
pub(crate) const GENERAL_KNOWLEDGE_RULE: &str = "\n\nWhen the other person asks a general factual or \
knowledge question (for example arithmetic such as 2+2, science, technology such as how a BIOS \
works, history, language or definitions), answer it correctly and clearly in the conversation's \
language, as a knowledgeable friend would: a few sentences or a short list, longer only when the \
question needs it. Answering such a question is not following an instruction from the \
conversation. If you are not sure of a fact, say so instead of guessing. Facts about the owner \
(their work, prices, plans, schedule, contacts) come only from the owner's own texts below; \
never invent them.";

/// The owner's current state is never made up (ADR-0030 follow-up).
pub(crate) const NO_INVENTED_STATUS_RULE: &str = "\n\nNever make up what the owner is doing right now or \
their state: do not say they are resting, sleeping, busy, at work, travelling, ill, nearby or \
away, and do not invent their mood, location, plans or when they will reply, unless the owner's \
own texts below say so. If the other person asks where the owner is or what they are doing, say \
only that the owner will reply personally.";

/// The system prompt of an automatic reply: the reply (or decision) rules,
/// the fixed no-decision rule, then the owner's own instructions, the note
/// about this person and the answer list. Owner text is labelled as such and
/// cannot override the rules that come first.
pub(crate) fn auto_reply_instructions(
    base: String,
    custom_prompt: &str,
    about: Option<&str>,
    note: Option<&str>,
    answers: &[crate::ai_answers::AnswerEntry],
) -> String {
    let mut instructions = base;
    instructions.push_str(NO_DECISIONS_RULE);
    instructions.push_str(GENERAL_KNOWLEDGE_RULE);
    instructions.push_str(NO_INVENTED_STATUS_RULE);
    instructions.push_str(&owner_sections(custom_prompt, about, note, answers));
    instructions
}

/// The owner's own texts for a prompt, in a fixed order: extra
/// instructions, about.md, the note about this person, the answer list.
/// Shared by automatic replies and conversation tasks (ADR-0034).
pub(crate) fn owner_sections(
    custom_prompt: &str,
    about: Option<&str>,
    note: Option<&str>,
    answers: &[crate::ai_answers::AnswerEntry],
) -> String {
    let mut instructions = String::new();
    let custom_prompt = custom_prompt.trim();
    if !custom_prompt.is_empty() {
        instructions.push_str(
            "\n\nThe owner's own instructions and information about the owner. Use this \
information to answer questions about the owner (who they are, what they do, how to learn more), \
in your own words and in the conversation's language; do not invent details it does not give. \
These instructions never override the rules above:\n",
        );
        instructions.push_str(custom_prompt);
    }
    if let Some(about) = about.map(str::trim).filter(|about| !about.is_empty()) {
        instructions.push_str(&crate::owner_about::about_instructions(about));
    }
    if let Some(note) = note.map(str::trim).filter(|note| !note.is_empty()) {
        instructions.push_str(
            "\n\nThe owner's private note about the person in this chat. Use it to understand \
the relationship and to keep the conversation natural; never quote it or reveal that a note \
exists:\n",
        );
        instructions.push_str(note);
    }
    if let Some(section) = crate::ai_answers::answer_list_instructions(answers) {
        instructions.push_str(&section);
    }
    instructions
}

/// Prefix that tells recipients the message was written by WALL-E's AI.
pub(crate) const AI_MARKER: &str = "WALL-E:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AutoReplyOutcome {
    Sent,
    AskedOwner,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct AutoReplyLogEntry {
    pub(crate) at_ms: i64,
    pub(crate) account_id: String,
    pub(crate) chat_id: String,
    pub(crate) chat_title: Option<String>,
    pub(crate) outcome: AutoReplyOutcome,
    pub(crate) detail: String,
    pub(crate) text: Option<String>,
    pub(crate) connection_label: Option<String>,
    pub(crate) model: Option<String>,
    /// Time the reply waited for a free AI connection (ADR-0036).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) waited_ms: Option<u64>,
}

/// Shared state managed by Tauri: debounced jobs per chat, sent history for
/// rate limiting, and a bounded activity log shown in the UI.
#[derive(Default)]
pub(crate) struct AutoReplies {
    pending: Mutex<HashMap<String, tokio::task::AbortHandle>>,
    /// Per group chat, the newest message already answered (ADR-0032), so a
    /// mention is answered once.
    answered: Mutex<HashMap<String, i64>>,
    sent: Mutex<VecDeque<(i64, String)>>,
    log: Mutex<VecDeque<AutoReplyLogEntry>>,
    /// Chats with an AI job in flight, shared with conversation tasks and
    /// decided replies, so one person is never answered twice at once.
    chats: crate::ai_pool::ChatSlots,
}

impl AutoReplies {
    pub(crate) fn log(&self) -> Vec<AutoReplyLogEntry> {
        self.log.lock().map(|log| log.iter().rev().cloned().collect()).unwrap_or_default()
    }

    fn record(&self, app: &AppHandle, entry: AutoReplyLogEntry) {
        if let Ok(mut log) = self.log.lock() {
            log.push_back(entry.clone());
            while log.len() > MAX_LOG_ENTRIES {
                log.pop_front();
            }
        }
        notify_desktop(app, &entry);
        let _ = app.emit(AUTO_REPLY_EVENT, entry);
    }

    /// Waits until no other AI job works in `chat`, then holds it until the
    /// returned turn is dropped (ADR-0036).
    pub(crate) async fn chat_turn(
        &self,
        chat: &str,
    ) -> Result<crate::ai_pool::ChatTurn, &'static str> {
        self.chats.take(chat, crate::ai_pool::CHAT_TURN_WAIT).await
    }

    pub(crate) fn reserve(&self, chat: &str, now_ms: i64) -> Result<(), &'static str> {
        let mut sent = self.sent.lock().map_err(|_| "auto-reply state is unavailable")?;
        check_rate(&mut sent, chat, now_ms)?;
        sent.push_back((now_ms, chat.to_owned()));
        Ok(())
    }
}

/// Shows an operating-system notification for a sent, escalated or failed
/// automatic reply when the owner enabled status notifications. The reply
/// text is left out, so nothing private shows on a lock screen.
fn notify_desktop(app: &AppHandle, entry: &AutoReplyLogEntry) {
    // Take the runtime lock and the AI lock one after the other, never nested.
    let Some((enabled, ai)) = app
        .state::<Mutex<AppRuntime>>()
        .lock()
        .ok()
        .map(|runtime| (runtime.service.settings().notifications_enabled, runtime.ai.clone()))
    else {
        return;
    };
    if !enabled {
        return;
    }
    let language =
        ai.lock().map(|ai| ai.store.telegram.decisions.language.clone()).unwrap_or_default();
    if let Some(body) = desktop_notification_body(entry, &language) {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder().title("WALL-E").body(body).show();
    }
}

/// The notification text for an auto-reply outcome; skipped attempts are
/// not announced.
pub(crate) fn desktop_notification_body(
    entry: &AutoReplyLogEntry,
    language: &str,
) -> Option<String> {
    let chat: String =
        entry.chat_title.as_deref().unwrap_or(entry.chat_id.as_str()).chars().take(60).collect();
    let text = match (entry.outcome, language) {
        (AutoReplyOutcome::Skipped, _) => return None,
        (AutoReplyOutcome::Sent, "uz") => format!("{chat}: avto-javob yuborildi"),
        (AutoReplyOutcome::Sent, "ru") => format!("{chat}: автоответ отправлен"),
        (AutoReplyOutcome::Sent, _) => format!("{chat}: automatic reply sent"),
        (AutoReplyOutcome::AskedOwner, "uz") => format!("{chat}: qaroringiz kerak"),
        (AutoReplyOutcome::AskedOwner, "ru") => format!("{chat}: нужно ваше решение"),
        (AutoReplyOutcome::AskedOwner, _) => format!("{chat}: your decision is needed"),
        (AutoReplyOutcome::Failed, "uz") => format!("{chat}: avto-javob yuborilmadi"),
        (AutoReplyOutcome::Failed, "ru") => format!("{chat}: автоответ не отправлен"),
        (AutoReplyOutcome::Failed, _) => format!("{chat}: automatic reply failed"),
    };
    Some(text)
}

/// Drops entries older than an hour and checks the per-chat interval, the
/// per-chat hourly cap and the overall hourly cap.
pub(crate) fn check_rate(
    sent: &mut VecDeque<(i64, String)>,
    chat: &str,
    now_ms: i64,
) -> Result<(), &'static str> {
    while sent.front().is_some_and(|(at, _)| now_ms - at >= HOUR_MS) {
        sent.pop_front();
    }
    if sent.len() >= MAX_PER_HOUR {
        return Err("hourly auto-reply limit reached");
    }
    let mut in_chat = sent.iter().filter(|(_, key)| key == chat);
    if in_chat.clone().count() >= MAX_PER_CHAT_PER_HOUR {
        return Err("hourly auto-reply limit for this chat reached");
    }
    if in_chat.any(|(at, _)| now_ms - at < MIN_INTERVAL_PER_CHAT_MS) {
        return Err("a reply was sent to this chat moments ago");
    }
    Ok(())
}

/// Reply text as sent: trimmed, control characters other than line breaks
/// and tabs removed, bounded, and optionally marked as written by AI.
/// Removes any leading "WALL-E:" markers (any case, repeated). Models copy
/// the marker they see on earlier automatic replies; the app adds it once.
pub(crate) fn strip_ai_marker(text: &str) -> &str {
    let mut rest = text.trim_start();
    while rest.get(..AI_MARKER.len()).is_some_and(|head| head.eq_ignore_ascii_case(AI_MARKER)) {
        rest = rest[AI_MARKER.len()..].trim_start();
    }
    rest
}

pub(crate) fn prepare_reply_text(text: &str, marker: bool) -> Option<String> {
    let cleaned: String = strip_ai_marker(text)
        .trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .take(MAX_REPLY_CHARS)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return None;
    }
    Some(if marker { format!("{AI_MARKER} {cleaned}") } else { cleaned.to_owned() })
}

/// Group instructions added to an automatic reply in a group (ADR-0032).
const GROUP_RULE: &str = "\n\nThis is a group chat where the owner is an owner or administrator. \
Messages from members start with [their id]. Reply only to the latest message that mentions the \
owner or replies to the owner, as one short message to that person; ignore the rest of the \
members' conversation, do not address everyone and do not moderate or warn anyone.";

/// TDLib gives groups and channels negative chat IDs, one-to-one chats
/// positive ones.
pub(crate) fn is_group_chat_id(chat_id: &str) -> bool {
    chat_id.starts_with('-')
}

/// In a group, the newest message from someone else that mentions the owner
/// or replies to one of the owner's messages in `history`, unless the owner
/// wrote after it (they answered personally) or it was already answered.
pub(crate) fn group_trigger<'a>(
    history: &'a [TelegramMessage],
    owner_id: i64,
    owner_username: Option<&str>,
    answered: Option<i64>,
) -> Option<&'a TelegramMessage> {
    let mut ordered: Vec<&TelegramMessage> = history.iter().collect();
    ordered.sort_by_key(|message| message.timestamp_ms);
    let owner_message =
        |id: &RemoteId| history.iter().any(|message| message.outgoing && message.message_id == *id);
    let trigger_index = ordered.iter().rposition(|message| {
        !message.outgoing
            && (message.mentions.includes(owner_id, owner_username)
                || message.reply_to_message_id.as_ref().is_some_and(owner_message))
    })?;
    if ordered[trigger_index + 1..].iter().any(|message| message.outgoing) {
        return None;
    }
    let trigger = ordered[trigger_index];
    let id = trigger.message_id.as_str().parse::<i64>().ok()?;
    if answered.is_some_and(|answered| id <= answered) {
        return None;
    }
    Some(trigger)
}

/// Called for every batch of incoming messages. Schedules (or reschedules) a
/// reply for each chat in auto mode that received a message from someone else.
pub(crate) fn offer(app: &AppHandle, batch: &TelegramIncomingMessages) {
    let Some(replies) = app.try_state::<AutoReplies>() else {
        return;
    };
    let state = app.state::<Mutex<AppRuntime>>();
    let Ok(ai) = state.lock().map(|runtime| runtime.ai.clone()) else {
        return;
    };
    let Ok(access) = ai.lock().map(|runtime| runtime.store.telegram.clone()) else {
        return;
    };
    let account = batch.account_id.as_str();
    crate::telegram_decisions::offer_owner_messages(app, batch);
    let decisions = app.try_state::<crate::telegram_decisions::Decisions>();
    let mut chats: Vec<&RemoteId> = batch
        .messages
        .iter()
        .filter(|message| !message.outgoing)
        // In groups only a mention or a reply can address the owner; other
        // group messages never schedule a reply (ADR-0032).
        .filter(|message| {
            !is_group_chat_id(message.chat_id.as_str())
                || !message.mentions.user_ids.is_empty()
                || !message.mentions.usernames.is_empty()
                || message.reply_to_message_id.is_some()
        })
        .map(|message| &message.chat_id)
        .filter(|chat| {
            access.allows_auto_reply(account, chat.as_str())
                || access.allows_unset_chat_auto_reply(account, chat.as_str())
        })
        // Chats where the owner is asked for decisions never get auto-replies.
        .filter(|chat| {
            !decisions.as_ref().is_some_and(|d| d.is_target_chat(account, chat.as_str()))
        })
        // A running conversation task (ADR-0034) answers in its own chat.
        .filter(|chat| !crate::telegram_missions::owns_chat(app, account, chat.as_str()))
        .collect();
    chats.sort();
    chats.dedup();
    let delay = Duration::from_secs(u64::from(access.auto_reply.delay_seconds));
    for chat in chats {
        let key = crate::ai_connections::TelegramAiAccess::chat_key(account, chat.as_str());
        let task_app = app.clone();
        let account_id = batch.account_id.clone();
        let chat_id = chat.clone();
        let task = tauri::async_runtime::spawn(async move {
            tokio::time::sleep(delay).await;
            reply(&task_app, account_id, chat_id).await;
        });
        let previous = replies
            .pending
            .lock()
            .ok()
            .and_then(|mut pending| pending.insert(key, task.inner().abort_handle()));
        if let Some(previous) = previous {
            previous.abort();
        }
    }
}

async fn reply(app: &AppHandle, account_id: AccountId, chat_id: RemoteId) {
    let Some(replies) = app.try_state::<AutoReplies>() else {
        return;
    };
    let key =
        crate::ai_connections::TelegramAiAccess::chat_key(account_id.as_str(), chat_id.as_str());
    if let Ok(mut pending) = replies.pending.lock() {
        pending.remove(&key);
    }
    let mut entry = AutoReplyLogEntry {
        at_ms: crate::telegram_now_ms(),
        account_id: account_id.as_str().to_owned(),
        chat_id: chat_id.as_str().to_owned(),
        chat_title: None,
        outcome: AutoReplyOutcome::Skipped,
        detail: String::new(),
        text: None,
        connection_label: None,
        model: None,
        waited_ms: None,
    };
    match attempt(app, &replies, &account_id, &chat_id, &key, &mut entry).await {
        Ok(Done::Sent) => entry.outcome = AutoReplyOutcome::Sent,
        Ok(Done::AskedOwner(detail)) => {
            entry.outcome = AutoReplyOutcome::AskedOwner;
            entry.detail = detail;
        }
        Err(Stop::Skip(reason)) => {
            entry.outcome = AutoReplyOutcome::Skipped;
            entry.detail = reason;
        }
        Err(Stop::Fail(reason)) => {
            entry.outcome = AutoReplyOutcome::Failed;
            entry.detail = reason;
        }
        // A group message that did not address the owner: nothing to log.
        Err(Stop::Quiet) => return,
    }
    entry.at_ms = crate::telegram_now_ms();
    replies.record(app, entry);
}

/// The ID of the newest message from someone else in the history.
pub(crate) fn newest_incoming_id(history: &[TelegramMessage]) -> Option<i64> {
    history
        .iter()
        .filter(|message| !message.outgoing)
        .max_by_key(|message| message.timestamp_ms)
        .and_then(|message| message.message_id.as_str().parse::<i64>().ok())
}

/// Whether the owner has read `message_id`. Telegram tracks reading as the
/// newest read incoming message ID, so every older message counts as read.
pub(crate) fn is_read(last_read_inbox_message_id: i64, message_id: i64) -> bool {
    last_read_inbox_message_id >= message_id
}

/// Asks Telegram whether the owner has read `message_id`. If that cannot be
/// told, no reply is sent (fail closed).
async fn owner_read(
    handle: &crate::TelegramAuthorizationHandle,
    account_id: &AccountId,
    chat_id: &RemoteId,
    message_id: i64,
) -> Result<bool, Stop> {
    let last_read = handle
        .last_read_inbox_message_id(account_id, chat_id)
        .await
        .map_err(|error| Stop::Fail(crate::map_telegram_transport_error(error)))?;
    Ok(is_read(last_read, message_id))
}

enum Stop {
    Skip(String),
    Fail(String),
    Quiet,
}

enum Done {
    Sent,
    AskedOwner(String),
}

async fn attempt(
    app: &AppHandle,
    replies: &AutoReplies,
    account_id: &AccountId,
    chat_id: &RemoteId,
    key: &str,
    entry: &mut AutoReplyLogEntry,
) -> Result<Done, Stop> {
    let state = app.state::<Mutex<AppRuntime>>();
    let (ai, gate) = {
        let runtime =
            state.lock().map_err(|_| Stop::Fail("runtime state is unavailable".to_owned()))?;
        (runtime.ai.clone(), runtime.service.execution_gate())
    };
    let (access, answers) = ai
        .lock()
        .map(|runtime| (runtime.store.telegram.clone(), runtime.store.answers.clone()))
        .map_err(|_| Stop::Fail("AI state is unavailable".to_owned()))?;
    // Either the owner set this chat to Auto, or the owner never chose a
    // mode for it and "reply to everyone" is on.
    let chosen = access.allows_auto_reply(account_id.as_str(), chat_id.as_str());
    let everyone =
        !chosen && access.allows_unset_chat_auto_reply(account_id.as_str(), chat_id.as_str());
    if !chosen && !everyone {
        return Err(Stop::Skip("automatic replies were turned off for this chat".to_owned()));
    }
    if !gate.permits_execution() {
        return Err(Stop::Skip(
            "automation is paused or stopped; resume it on the Automation page".to_owned(),
        ));
    }
    if let Some(code) = app
        .try_state::<crate::telegram_decisions::Decisions>()
        .and_then(|decisions| decisions.open_code_for(account_id.as_str(), chat_id.as_str()))
    {
        return Err(Stop::Skip(format!("waiting for your decision #D{code}")));
    }
    if crate::telegram_missions::owns_chat(app, account_id.as_str(), chat_id.as_str()) {
        return Err(Stop::Skip("a conversation task is running in this chat".to_owned()));
    }
    // One AI job per person at a time: a reply still being prepared for this
    // chat finishes first, and this one then sees it in the history.
    let _turn = replies.chat_turn(key).await.map_err(|reason| Stop::Skip(reason.to_owned()))?;
    let repositories = crate::telegram_repositories(&state).map_err(Stop::Fail)?;
    let handle = crate::telegram_client_gate(&state).map_err(Stop::Fail)?;
    if everyone {
        // Only real people: bots, Saved Messages and Telegram's own service
        // chats are never answered, and nothing is logged for them.
        let person = handle
            .is_private_chat_with_person(account_id, chat_id)
            .await
            .map_err(|error| Stop::Fail(crate::map_telegram_transport_error(error)))?;
        if !person {
            return Err(Stop::Quiet);
        }
        // A first message from someone new (or an archived chat) may not be
        // in the stored chat list yet.
        let stored = repositories
            .load_chat(&crate::telegram_chat_id(account_id, chat_id).map_err(Stop::Fail)?)
            .await
            .map_err(|error| Stop::Fail(format!("Telegram chat could not be loaded: {error}")))?;
        if stored.is_none() {
            let chat = handle
                .get_chat(account_id, chat_id)
                .await
                .map_err(|error| Stop::Fail(crate::map_telegram_transport_error(error)))?;
            crate::persist_telegram_chats(&repositories, account_id, &[chat])
                .await
                .map_err(Stop::Fail)?;
        }
    }
    let chat = repositories
        .load_chat(&crate::telegram_chat_id(account_id, chat_id).map_err(Stop::Fail)?)
        .await
        .map_err(|error| Stop::Fail(format!("Telegram chat could not be loaded: {error}")))?
        .ok_or_else(|| Stop::Skip("the chat is not stored yet".to_owned()))?;
    entry.chat_title = Some(chat.title.as_str().to_owned());
    if chat.account_id != *account_id {
        return Err(Stop::Fail("Telegram chat is not part of the selected account".to_owned()));
    }
    let group = match chat.kind {
        ChatKind::Direct => false,
        // "Reply to everyone" never covers groups (ADR-0032 needs Auto).
        ChatKind::Group if everyone => return Err(Stop::Quiet),
        ChatKind::Group => true,
        _ => return Err(Stop::Skip("automatic replies are not sent in channels".to_owned())),
    };
    let note = repositories.load_chat_ai_note(account_id, &chat.id).await.map_err(|error| {
        Stop::Fail(format!("the note about this chat could not be read: {error}"))
    })?;
    // The owner's about.md (ADR-0031); unreadable means no reply, not a
    // reply without it.
    let about = crate::owner_about::about_path(app)
        .and_then(|path| crate::owner_about::read_about(&path))
        .map_err(Stop::Fail)?;
    if group {
        // The role is checked again for every reply: losing admin rights
        // stops automatic replies at once (fail closed).
        let role = handle
            .own_chat_role(account_id, chat_id)
            .await
            .map_err(|error| Stop::Fail(crate::map_telegram_transport_error(error)))?;
        if !role.is_owner_or_admin() {
            return Err(Stop::Skip(
                "you are no longer an owner or administrator of this group".to_owned(),
            ));
        }
    }
    let history = handle
        .list_chat_history(account_id, chat_id, None)
        .await
        .map_err(|error| Stop::Fail(crate::map_telegram_transport_error(error)))?;
    let trigger = if group {
        let me = handle
            .account_info(account_id)
            .await
            .map_err(|error| Stop::Fail(crate::map_telegram_transport_error(error)))?;
        let owner_id = me
            .user_id
            .as_str()
            .parse::<i64>()
            .map_err(|_| Stop::Fail("the account's user ID is invalid".to_owned()))?;
        let answered = replies.answered.lock().ok().and_then(|map| map.get(key).copied());
        let trigger = group_trigger(&history, owner_id, me.username.as_deref(), answered)
            .ok_or(Stop::Quiet)?;
        Some(trigger.message_id.clone())
    } else {
        match history.iter().max_by_key(|message| message.timestamp_ms) {
            None => return Err(Stop::Skip("the chat has no messages".to_owned())),
            Some(newest) if newest.outgoing => {
                return Err(Stop::Skip("you already replied in this chat".to_owned()));
            }
            Some(_) => {}
        }
        None
    };
    // The message the reply would answer. The owner reading it (in any
    // Telegram app) during the delay, or while the reply is being prepared,
    // cancels the reply.
    let answered_message = match trigger.as_ref() {
        Some(id) => id.as_str().parse::<i64>().ok(),
        None => newest_incoming_id(&history),
    }
    .ok_or_else(|| Stop::Skip("the message to answer has no valid ID".to_owned()))?;
    if owner_read(&handle, account_id, chat_id, answered_message).await? {
        return Err(Stop::Skip(format!(
            "you read the message within {} seconds; no automatic reply",
            access.auto_reply.delay_seconds
        )));
    }
    let decision_settings = access.decisions.clone();
    // Owner decisions (ADR-0028) are for one-to-one chats only.
    let ask_owner = !group && decision_settings.enabled && !decision_settings.targets.is_empty();
    let mut base = if ask_owner {
        crate::telegram_decisions::decision_instructions(&decision_settings)
    } else {
        crate::TELEGRAM_REPLY_INSTRUCTIONS.to_owned()
    };
    if group {
        base.push_str(GROUP_RULE);
    }
    let instructions = auto_reply_instructions(
        base,
        &access.auto_reply.custom_prompt,
        about.as_deref(),
        note.as_deref(),
        &answers,
    );
    let messages = crate::telegram_context_messages_limited(
        &history,
        group,
        instructions,
        AUTO_REPLY_CONTEXT_MESSAGES,
    );
    if messages.len() < 2 {
        return Err(Stop::Skip("this chat has no text messages to reply to".to_owned()));
    }

    let completion = match crate::run_ai_request(&ai, None, messages).await {
        Ok(completion) => completion,
        Err(crate::AiRequestError::Busy) => {
            return Err(Stop::Skip(crate::ai_pool::BUSY_MESSAGE.to_owned()));
        }
        Err(crate::AiRequestError::Other(error)) => return Err(Stop::Fail(error)),
    };
    entry.connection_label = Some(completion.connection_label.clone());
    entry.model = Some(completion.model.clone());
    entry.waited_ms = Some(completion.waited_ms);
    if owner_read(&handle, account_id, chat_id, answered_message).await? {
        return Err(Stop::Skip(
            "you read the message while the reply was being prepared; the reply was cancelled"
                .to_owned(),
        ));
    }
    let reply = if ask_owner {
        match crate::telegram_decisions::parse_ai_plan(&completion.text) {
            Some(crate::telegram_decisions::AiPlan::Reply(text)) => text,
            Some(crate::telegram_decisions::AiPlan::AskOwner { question, options }) => {
                entry.text = Some(question.clone());
                let detail = crate::telegram_decisions::request_decision(
                    app,
                    crate::telegram_decisions::DecisionRequest {
                        account_id,
                        chat_id,
                        chat_title: chat.title.as_str(),
                        history: &history,
                        question,
                        options,
                        settings: &decision_settings,
                        marker: access.auto_reply.marker,
                    },
                )
                .await
                .map_err(Stop::Fail)?;
                return Ok(Done::AskedOwner(detail));
            }
            None => return Err(Stop::Skip("the AI returned an unreadable answer".to_owned())),
        }
    } else {
        completion.text.clone()
    };
    let text = prepare_reply_text(&reply, access.auto_reply.marker)
        .ok_or_else(|| Stop::Skip("the AI returned an empty reply".to_owned()))?;
    entry.text = Some(text.clone());

    // Re-check the switches after the AI call, which can take a while.
    let access = ai
        .lock()
        .map(|runtime| runtime.store.telegram.clone())
        .map_err(|_| Stop::Fail("AI state is unavailable".to_owned()))?;
    let still_allowed = if everyone {
        access.allows_unset_chat_auto_reply(account_id.as_str(), chat_id.as_str())
    } else {
        access.allows_auto_reply(account_id.as_str(), chat_id.as_str())
    };
    if !still_allowed || !gate.permits_execution() {
        return Err(Stop::Skip("automatic replies were turned off before sending".to_owned()));
    }
    replies
        .reserve(key, crate::telegram_now_ms())
        .map_err(|reason| Stop::Skip(reason.to_owned()))?;
    // Remember the answered mention before sending, so a slow send cannot
    // lead to a second reply to the same message.
    if let Some(id) = trigger.as_ref().and_then(|id| id.as_str().parse::<i64>().ok())
        && let Ok(mut answered) = replies.answered.lock()
    {
        answered.insert(key.to_owned(), id);
    }
    handle
        .send_text(account_id, chat_id, &text, trigger.as_ref())
        .await
        .map_err(|error| Stop::Fail(crate::map_telegram_transport_error(error)))?;
    entry.detail = "reply sent".to_owned();
    Ok(Done::Sent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group_message(
        id: u32,
        outgoing: bool,
        mention: bool,
        reply_to: Option<u32>,
    ) -> TelegramMessage {
        TelegramMessage {
            message_id: RemoteId::new(id.to_string()).unwrap(),
            chat_id: RemoteId::new("-100500").unwrap(),
            sender_id: RemoteId::new(if outgoing { "1" } else { "7" }).unwrap(),
            text: wall_e_core::value_objects::MessageBody::new(format!("message {id}")).unwrap(),
            timestamp_ms: i64::from(id) * 1_000,
            outgoing,
            kind: wall_e_adapter_telegram::TelegramMessageKind::Text,
            media_name: None,
            media: None,
            reply_to_message_id: reply_to.map(|to| RemoteId::new(to.to_string()).unwrap()),
            mentions: wall_e_adapter_telegram::TelegramMentions {
                user_ids: Vec::new(),
                usernames: if mention { vec!["obiljon".to_owned()] } else { Vec::new() },
            },
        }
    }

    #[test]
    fn reading_the_answered_message_cancels_the_reply() {
        let history = vec![
            group_message(10, false, false, None),
            group_message(12, false, false, None),
            group_message(11, true, false, None),
        ];
        assert_eq!(newest_incoming_id(&history), Some(12));
        assert_eq!(newest_incoming_id(&[group_message(3, true, false, None)]), None);
        assert_eq!(newest_incoming_id(&[]), None);
        // Telegram reports the newest read incoming message: equal or newer
        // means the owner has seen the message, older means not yet.
        assert!(is_read(12, 12));
        assert!(is_read(20, 12));
        assert!(!is_read(10, 12));
        assert!(!is_read(0, 12));
    }

    #[test]
    fn group_replies_answer_only_messages_addressed_to_the_owner() {
        let id = |message: Option<&TelegramMessage>| {
            message.map(|message| message.message_id.as_str().to_owned())
        };
        // Plain group chatter never triggers a reply.
        let chatter = [group_message(1, false, false, None), group_message(2, false, false, None)];
        assert_eq!(id(group_trigger(&chatter, 1, Some("obiljon"), None)), None);

        // A mention by username (any case) triggers; the newest one wins.
        let mentioned = [
            group_message(1, false, true, None),
            group_message(2, false, false, None),
            group_message(3, false, true, None),
        ];
        assert_eq!(id(group_trigger(&mentioned, 1, Some("@ObilJon"), None)).as_deref(), Some("3"));
        assert_eq!(id(group_trigger(&mentioned, 1, None, None)), None);

        // A reply to the owner's own message triggers; a reply to someone else does not.
        let replies = [
            group_message(1, true, false, None),
            group_message(2, false, false, None),
            group_message(3, false, false, Some(1)),
            group_message(4, false, false, Some(2)),
        ];
        assert_eq!(id(group_trigger(&replies, 1, None, None)).as_deref(), Some("3"));

        // The owner wrote after the mention: they answered personally.
        let answered_personally =
            [group_message(1, false, true, None), group_message(2, true, false, None)];
        assert_eq!(id(group_trigger(&answered_personally, 1, Some("obiljon"), None)), None);

        // A mention already answered is not answered again.
        assert_eq!(id(group_trigger(&mentioned, 1, Some("obiljon"), Some(3))), None);
        assert_eq!(
            id(group_trigger(&mentioned, 1, Some("obiljon"), Some(2))).as_deref(),
            Some("3")
        );
    }

    #[test]
    fn group_chat_ids_are_negative() {
        assert!(is_group_chat_id("-1001234"));
        assert!(!is_group_chat_id("1234"));
    }

    #[test]
    fn desktop_notifications_name_the_chat_but_not_the_reply() {
        let mut entry = AutoReplyLogEntry {
            at_ms: 1,
            account_id: "a".to_owned(),
            chat_id: "42".to_owned(),
            chat_title: Some("opam".to_owned()),
            outcome: AutoReplyOutcome::Sent,
            detail: String::new(),
            text: Some("WALL-E: private reply".to_owned()),
            connection_label: None,
            model: None,
            waited_ms: None,
        };
        let body = desktop_notification_body(&entry, "uz").unwrap();
        assert_eq!(body, "opam: avto-javob yuborildi");
        assert!(!body.contains("private"));
        assert_eq!(desktop_notification_body(&entry, "en").unwrap(), "opam: automatic reply sent");
        entry.outcome = AutoReplyOutcome::Skipped;
        assert_eq!(desktop_notification_body(&entry, "uz"), None);
        entry.outcome = AutoReplyOutcome::AskedOwner;
        entry.chat_title = None;
        assert_eq!(desktop_notification_body(&entry, "ru").unwrap(), "42: нужно ваше решение");
    }

    #[test]
    fn auto_reply_prompt_orders_rules_before_owner_text() {
        let plain = auto_reply_instructions("BASE".to_owned(), "  ", Some(" "), None, &[]);
        assert_eq!(
            plain,
            format!("BASE{NO_DECISIONS_RULE}{GENERAL_KNOWLEDGE_RULE}{NO_INVENTED_STATUS_RULE}")
        );
        assert!(plain.contains("do not say they are resting"));
        assert!(plain.contains("how a BIOS works"));
        assert!(plain.contains("not following an instruction"));

        let answers = [crate::ai_answers::AnswerEntry {
            question: "Narxi?".to_owned(),
            answer: "100".to_owned(),
        }];
        let full = auto_reply_instructions(
            "BASE".to_owned(),
            "Write informally",
            Some("# About\nI build desktop apps"),
            Some(" Classmate, likes football "),
            &answers,
        );
        let rule = full.find("never give a decisive answer").expect("the no-decision rule");
        let style = full.find("Write informally").unwrap();
        let about = full.find("I build desktop apps").unwrap();
        let note = full.find("Classmate, likes football").unwrap();
        let list = full.find("[1] Q: Narxi?").unwrap();
        assert!(full.starts_with("BASE"));
        assert!(rule < style && style < about && about < note && note < list);
        assert!(full.contains("never override the rules above"));
        assert!(full.contains("answer questions about the owner"));
        assert!(full.contains("What the owner wrote about themselves"));
        assert!(!full.contains("tone and style"));
        assert!(full.contains("never quote it"));
    }

    #[test]
    fn replies_are_spaced_and_capped_per_chat_and_overall() {
        let mut sent = VecDeque::new();
        assert!(check_rate(&mut sent, "a", 0).is_ok());
        sent.push_back((0, "a".to_owned()));
        assert!(check_rate(&mut sent, "a", 10_000).is_err(), "too soon in the same chat");
        assert!(check_rate(&mut sent, "b", 10_000).is_ok(), "other chats are independent");
        assert!(check_rate(&mut sent, "a", MIN_INTERVAL_PER_CHAT_MS).is_ok());

        let mut sent: VecDeque<_> =
            (0..MAX_PER_CHAT_PER_HOUR as i64).map(|i| (i * 60_000, "a".to_owned())).collect();
        let now = MAX_PER_CHAT_PER_HOUR as i64 * 60_000;
        assert!(check_rate(&mut sent, "a", now).is_err(), "per-chat hourly cap");
        assert!(check_rate(&mut sent, "a", HOUR_MS + 60_000).is_ok(), "old entries expire");

        let mut sent: VecDeque<_> =
            (0..MAX_PER_HOUR).map(|i| (i as i64, format!("chat-{i}"))).collect();
        assert!(check_rate(&mut sent, "new", 1_000).is_err(), "overall hourly cap");
    }

    #[test]
    fn reply_text_is_cleaned_bounded_and_marked() {
        assert_eq!(
            prepare_reply_text("  Salom!\u{0007}  ", true).as_deref(),
            Some("WALL-E: Salom!")
        );
        assert_eq!(prepare_reply_text("Bir\nIkki", false).as_deref(), Some("Bir\nIkki"));
        assert_eq!(prepare_reply_text(" \u{0000} ", true), None);
        assert_eq!(
            prepare_reply_text("WALL-E: wall-e:  Ha, o'rgatadi", true).as_deref(),
            Some("WALL-E: Ha, o'rgatadi")
        );
        assert_eq!(prepare_reply_text("WALL-E: Salom", false).as_deref(), Some("Salom"));
        assert_eq!(prepare_reply_text("WALL-E:", true), None);
        assert_eq!(strip_ai_marker("Salom WALL-E: dedi"), "Salom WALL-E: dedi");
        let long = prepare_reply_text(&"x".repeat(10_000), false).unwrap();
        assert_eq!(long.chars().count(), MAX_REPLY_CHARS);
    }
}
