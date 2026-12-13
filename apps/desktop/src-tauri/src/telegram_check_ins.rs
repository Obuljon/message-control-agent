//! Check-in tasks (ADR-0037): at a scheduled time WALL-E tells a fixed set
//! of people what work to do (one group post mentioning them, or a message in
//! each one-to-one chat), checks later who answered, reminds only those who
//! did not, and reports to the owner.
//!
//! The check-in itself never converses. Answers are detected by rules, never
//! by AI: the recipients' messages are not sent to an AI provider. Only the
//! owner's goal is, when the AI writes the message or a reminder. Every send
//! needs the automation gate open; groups need the owner to be creator or
//! administrator (re-checked before every send); one-to-one chats must
//! already have history. Rounds live in protected storage for 30 days.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use wall_e_adapter_ai::{AiMessage, AiRole};
use wall_e_adapter_telegram::{
    TelegramMentions, TelegramMessage, TelegramTextPart, text_with_mentions,
};
use wall_e_core::{AccountId, CheckInAnswerRule, CheckInDelivery, RemoteId, TaskAction, TaskId};

use crate::AppRuntime;
use crate::telegram_auto_reply::{AutoReplies, prepare_reply_text};
use crate::telegram_lifecycle::TelegramIncomingMessages;

pub(crate) const CHECK_IN_EVENT: &str = "telegram-check-in";

const TICK: Duration = Duration::from_secs(60);
const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 3_600_000;
const KEEP_MS: i64 = 30 * 24 * HOUR_MS;
const MAX_LOADED_ROUNDS: u32 = 500;
const MAX_LISTED_ROUNDS: usize = 30;
pub(crate) const MAX_MENTIONS_PER_MESSAGE: usize = 20;
const DIRECT_SEND_GAP: Duration = Duration::from_secs(2);
/// Time for Telegram to turn a sent message into a stored one.
const SETTLE: Duration = Duration::from_secs(2);
const MAX_ANSWER_CHARS: usize = 1_000;
const MAX_LOG_ENTRIES: usize = 40;
const HISTORY_PAGES: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RoundStatus {
    Open,
    Closed,
    Failed,
}

impl RoundStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReadState {
    Unknown,
    Read,
    NotRead,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RoundRecipient {
    pub(crate) user_id: i64,
    pub(crate) name: String,
    /// Direct delivery: the check-in message in this person's chat.
    pub(crate) sent_message_id: Option<String>,
    pub(crate) read: ReadState,
    pub(crate) answered_ms: Option<i64>,
    pub(crate) answer_message_id: Option<String>,
    /// The answer, bounded (owner choice 5 of ADR-0037).
    pub(crate) answer_text: Option<String>,
    pub(crate) reminders_sent: u8,
    /// Why this person did not get the check-in, if they did not.
    pub(crate) error: Option<String>,
}

impl RoundRecipient {
    fn answered(&self) -> bool {
        self.answered_ms.is_some()
    }

    /// Got the check-in and has not answered yet.
    fn waiting(&self) -> bool {
        self.error.is_none() && !self.answered()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RoundEvent {
    pub(crate) at_ms: i64,
    pub(crate) detail: String,
}

/// One run of a check-in task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Round {
    pub(crate) id: String,
    pub(crate) task_id: String,
    pub(crate) task_name: String,
    pub(crate) account_id: String,
    pub(crate) delivery: CheckInDelivery,
    pub(crate) goal: String,
    pub(crate) answer_rule: CheckInAnswerRule,
    pub(crate) status: RoundStatus,
    /// The text sent (without the mentions).
    pub(crate) text: Option<String>,
    pub(crate) started_ms: i64,
    pub(crate) closes_ms: i64,
    pub(crate) next_check_ms: Option<i64>,
    pub(crate) reminders: u8,
    pub(crate) reminders_done: u8,
    pub(crate) reminder_interval_minutes: u16,
    /// Group delivery: the round's own messages (post, extra mention
    /// messages and reminders); a reply to any of them is an answer.
    pub(crate) group_message_ids: Vec<String>,
    pub(crate) recipients: Vec<RoundRecipient>,
    pub(crate) log: Vec<RoundEvent>,
    pub(crate) error: Option<String>,
    pub(crate) closed_ms: Option<i64>,
    pub(crate) updated_ms: i64,
}

impl Round {
    fn push_log(&mut self, at_ms: i64, detail: impl Into<String>) {
        self.log.push(RoundEvent { at_ms, detail: detail.into() });
        if self.log.len() > MAX_LOG_ENTRIES {
            let extra = self.log.len() - MAX_LOG_ENTRIES;
            self.log.drain(..extra);
        }
    }

    fn group_chat(&self) -> Option<&str> {
        match &self.delivery {
            CheckInDelivery::Group { chat_id, .. } => Some(chat_id.as_str()),
            CheckInDelivery::Direct => None,
        }
    }

    fn title(&self) -> &str {
        match &self.delivery {
            CheckInDelivery::Group { chat_title, .. } => chat_title.as_str(),
            CheckInDelivery::Direct => self.task_name.as_str(),
        }
    }

    pub(crate) fn answered_count(&self) -> usize {
        self.recipients.iter().filter(|r| r.answered()).count()
    }

    fn everyone_answered(&self) -> bool {
        self.recipients.iter().all(|r| r.answered() || r.error.is_some())
    }
}

/// The owner's identity, for "mentions the owner".
#[derive(Debug, Clone)]
pub(crate) struct Owner {
    pub(crate) user_id: i64,
    pub(crate) username: Option<String>,
}

/// Whether `message` answers the check-in for `recipient` (ADR-0037 point 4).
/// `since_ms` is when the check-in was sent; `own_ids` are its messages.
pub(crate) fn is_answer(
    group: bool,
    rule: CheckInAnswerRule,
    own_ids: &[String],
    since_ms: i64,
    owner: &Owner,
    recipient: i64,
    message: &TelegramMessage,
) -> bool {
    if message.outgoing
        || message.timestamp_ms < since_ms
        || message.sender_id.as_str().parse::<i64>().ok() != Some(recipient)
    {
        return false;
    }
    let replies = message
        .reply_to_message_id
        .as_ref()
        .is_some_and(|id| own_ids.iter().any(|own| own == id.as_str()));
    match (group, rule) {
        (_, CheckInAnswerRule::ReplyOnly) => replies,
        (true, CheckInAnswerRule::ReplyOrMessage) => {
            replies || mentions_owner(&message.mentions, owner)
        }
        (false, CheckInAnswerRule::ReplyOrMessage) => true,
    }
}

fn mentions_owner(mentions: &TelegramMentions, owner: &Owner) -> bool {
    mentions.includes(owner.user_id, owner.username.as_deref())
}

fn clip(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect()
}

/// Records the first matching answer of each recipient in `messages`.
/// Returns whether anything changed.
pub(crate) fn record_answers(
    round: &mut Round,
    owner: &Owner,
    messages: &[TelegramMessage],
) -> bool {
    let group = round.group_chat().is_some();
    let mut ordered: Vec<&TelegramMessage> = messages.iter().collect();
    ordered.sort_by_key(|message| message.timestamp_ms);
    let mut changed = false;
    for index in 0..round.recipients.len() {
        if !round.recipients[index].waiting() {
            continue;
        }
        let recipient = &round.recipients[index];
        let own: Vec<String> = if group {
            round.group_message_ids.clone()
        } else {
            recipient.sent_message_id.iter().cloned().collect()
        };
        // In a one-to-one chat only that chat's messages count.
        let chat = recipient.user_id.to_string();
        let found = ordered.iter().find(|message| {
            (group || message.chat_id.as_str() == chat)
                && round.group_chat().is_none_or(|id| message.chat_id.as_str() == id)
                && is_answer(
                    group,
                    round.answer_rule,
                    &own,
                    round.started_ms,
                    owner,
                    recipient.user_id,
                    message,
                )
        });
        if let Some(message) = found {
            let recipient = &mut round.recipients[index];
            recipient.answered_ms = Some(message.timestamp_ms);
            recipient.answer_message_id = Some(message.message_id.as_str().to_owned());
            recipient.answer_text = Some(clip(message.text.as_str(), MAX_ANSWER_CHARS));
            // Writing an answer means the check-in was seen.
            recipient.read = ReadState::Read;
            changed = true;
        }
    }
    changed
}

/// What a due check should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckStep {
    /// Nothing is due yet.
    Wait,
    /// Close the round now (time is up, or everyone answered).
    Close,
    /// Remind the people still waiting, then check again at `next_ms`
    /// (`None`: no more reminders; the round closes at its end time).
    Remind { next_ms: Option<i64> },
    /// Checked; nothing left to remind.
    Checked,
}

/// Decides a check at `now_ms`. Reminders are spaced from the moment they
/// are sent, so a pause or a closed app never causes a burst.
pub(crate) fn next_step(round: &Round, now_ms: i64) -> CheckStep {
    if round.status != RoundStatus::Open {
        return CheckStep::Wait;
    }
    if now_ms >= round.closes_ms || round.everyone_answered() {
        return CheckStep::Close;
    }
    match round.next_check_ms {
        Some(due) if now_ms >= due => {
            if round.reminders_done < round.reminders {
                let after = round.reminders_done + 1;
                let next_ms = (after < round.reminders)
                    .then(|| now_ms + i64::from(round.reminder_interval_minutes) * MINUTE_MS);
                CheckStep::Remind { next_ms: next_ms.filter(|next| *next < round.closes_ms) }
            } else {
                CheckStep::Checked
            }
        }
        _ => CheckStep::Wait,
    }
}

/// Splits people into groups of at most `MAX_MENTIONS_PER_MESSAGE`.
pub(crate) fn mention_chunks(people: &[(i64, String)]) -> Vec<Vec<(i64, String)>> {
    people.chunks(MAX_MENTIONS_PER_MESSAGE).map(<[_]>::to_vec).collect()
}

/// A message body followed by mentions of `people`.
pub(crate) fn compose_mentions(
    body: &str,
    people: &[(i64, String)],
) -> (String, Vec<wall_e_adapter_telegram::TelegramMentionSpan>) {
    // Every mention reads "@Name"; the "@" is part of the clickable mention.
    let labels: Vec<String> = people
        .iter()
        .map(|(_, name)| if name.starts_with('@') { name.clone() } else { format!("@{name}") })
        .collect();
    let mut parts = Vec::new();
    if !body.is_empty() {
        parts.push(TelegramTextPart::Text(body));
        if !people.is_empty() {
            parts.push(TelegramTextPart::Text("\n\n"));
        }
    }
    for (index, ((user_id, _), label)) in people.iter().zip(&labels).enumerate() {
        if index > 0 {
            parts.push(TelegramTextPart::Text(", "));
        }
        parts.push(TelegramTextPart::Mention { user_id: *user_id, name: label.as_str() });
    }
    text_with_mentions(&parts)
}

struct Texts {
    reminder: &'static str,
    finished: &'static str,
    answered: &'static str,
    not_answered: &'static str,
    not_delivered: &'static str,
    read: &'static str,
    unread: &'static str,
    failed: &'static str,
}

fn texts(language: &str) -> Texts {
    match language {
        "ru" => Texts {
            reminder: "Напоминание: пожалуйста, ответьте на сообщение выше.",
            finished: "проверка завершена",
            answered: "ответили",
            not_answered: "не ответили",
            not_delivered: "не доставлено",
            read: "прочитал(а)",
            unread: "не прочитал(а)",
            failed: "проверка не выполнена",
        },
        "en" => Texts {
            reminder: "Reminder: please answer the message above.",
            finished: "check-in finished",
            answered: "answered",
            not_answered: "not answered",
            not_delivered: "not delivered",
            read: "read",
            unread: "not read",
            failed: "check-in failed",
        },
        _ => Texts {
            reminder: "Eslatma: iltimos, yuqoridagi xabarga javob bering.",
            finished: "tekshiruv tugadi",
            answered: "javob berdi",
            not_answered: "javob bermadi",
            not_delivered: "yetkazilmadi",
            read: "o'qidi",
            unread: "o'qimadi",
            failed: "tekshiruv bajarilmadi",
        },
    }
}

/// The owner's summary of a closed round.
pub(crate) fn report_text(round: &Round, language: &str) -> String {
    let t = texts(language);
    let headline = if round.status == RoundStatus::Failed { t.failed } else { t.finished };
    let mut lines = vec![format!(
        "{} {}: {headline} — {} {}/{}",
        crate::telegram_auto_reply::AI_MARKER,
        clip(round.title(), 60),
        t.answered,
        round.answered_count(),
        round.recipients.len()
    )];
    for recipient in &round.recipients {
        let name = clip(&recipient.name, 60);
        let line = if let Some(error) = &recipient.error {
            format!("⚠️ {name}: {} ({})", t.not_delivered, clip(error, 80))
        } else if recipient.answered() {
            let answer = recipient.answer_text.as_deref().map(|text| clip(text, 200));
            match answer.filter(|text| !text.is_empty()) {
                Some(answer) => format!("✅ {name}: {answer}"),
                None => format!("✅ {name}"),
            }
        } else {
            let read = match recipient.read {
                ReadState::Read => format!(" ({})", t.read),
                ReadState::NotRead => format!(" ({})", t.unread),
                ReadState::Unknown => String::new(),
            };
            format!("❌ {name}: {}{read}", t.not_answered)
        };
        lines.push(line);
    }
    let mut text = lines.join("\n");
    if text.chars().count() > 3_900 {
        text = text.chars().take(3_900).collect();
    }
    text
}

const OPENING_RULES: &str = "You write one message on behalf of the owner to people who must do \
some work. The owner's description of the work follows. Write a short, clear and polite message \
that tells them what to do and asks them to answer when done or if anything is unclear. Do not \
invent deadlines, amounts or details the description does not contain; do not add greetings to \
specific names. Write only the message text, without quotes.";

const REMINDER_RULES: &str = "You write one short, polite reminder on behalf of the owner to \
people who have not yet answered an earlier message about some work. The work is described \
below. Do not add new demands, do not pressure or threaten, do not invent details. One or two \
sentences. Write only the reminder text, without quotes.";

fn language_name(language: &str) -> &'static str {
    match language {
        "ru" => "Russian",
        "en" => "English",
        _ => "Uzbek (Latin script)",
    }
}

fn opening_messages(goal: &str, language: &str) -> Vec<AiMessage> {
    vec![
        AiMessage::new(
            AiRole::System,
            format!("{OPENING_RULES}\nWrite in {}.", language_name(language)),
        ),
        AiMessage::new(AiRole::User, format!("The work (from the owner):\n{goal}")),
    ]
}

fn reminder_messages(goal: &str, number: u8, language: &str) -> Vec<AiMessage> {
    vec![
        AiMessage::new(
            AiRole::System,
            format!("{REMINDER_RULES}\nWrite in {}.", language_name(language)),
        ),
        AiMessage::new(
            AiRole::User,
            format!("The work (from the owner):\n{goal}\n\nThis is reminder number {number}."),
        ),
    ]
}

/// Shared state managed by Tauri, mirroring protected storage once loaded.
#[derive(Default)]
pub(crate) struct CheckIns {
    rounds: Mutex<HashMap<String, Round>>,
    loaded: Mutex<bool>,
    load_lock: tokio::sync::Mutex<()>,
    /// One operation per round at a time (tick, live answers, owner actions).
    busy: tokio::sync::Mutex<()>,
}

impl CheckIns {
    fn is_loaded(&self) -> bool {
        self.loaded.lock().map(|loaded| *loaded).unwrap_or(false)
    }

    fn get(&self, id: &str) -> Option<Round> {
        self.rounds.lock().ok().and_then(|rounds| rounds.get(id).cloned())
    }

    fn open(&self) -> Vec<Round> {
        self.rounds
            .lock()
            .map(|rounds| {
                rounds.values().filter(|r| r.status == RoundStatus::Open).cloned().collect()
            })
            .unwrap_or_default()
    }

    fn list(&self) -> Vec<Round> {
        let mut list: Vec<Round> =
            self.rounds.lock().map(|rounds| rounds.values().cloned().collect()).unwrap_or_default();
        list.sort_by(|a, b| b.started_ms.cmp(&a.started_ms).then_with(|| b.id.cmp(&a.id)));
        list.truncate(MAX_LISTED_ROUNDS);
        list
    }
}

fn now_ms() -> i64 {
    crate::telegram_now_ms()
}

fn new_round_id() -> Result<String, String> {
    let mut bytes = [0_u8; 12];
    getrandom::fill(&mut bytes).map_err(|_| "a round identifier could not be generated")?;
    Ok(format!("checkin-{}", hex::encode(bytes)))
}

async fn ensure_loaded(app: &AppHandle) -> Result<(), String> {
    let check_ins = app.state::<CheckIns>();
    if check_ins.is_loaded() {
        return Ok(());
    }
    let _guard = check_ins.load_lock.lock().await;
    if check_ins.is_loaded() {
        return Ok(());
    }
    let state = app.state::<Mutex<AppRuntime>>();
    let repositories = crate::telegram_repositories(&state)?;
    let _ = repositories.delete_check_in_rounds_before(now_ms() - KEEP_MS).await;
    let rows = repositories
        .list_check_in_rounds(MAX_LOADED_ROUNDS)
        .await
        .map_err(|error| format!("check-ins could not be read: {error}"))?;
    let loaded: HashMap<String, Round> = rows
        .into_iter()
        .filter_map(|row| serde_json::from_str::<Round>(&row.data_json).ok())
        .map(|round| (round.id.clone(), round))
        .collect();
    if let Ok(mut map) = check_ins.rounds.lock() {
        *map = loaded;
    }
    if let Ok(mut flag) = check_ins.loaded.lock() {
        *flag = true;
    }
    Ok(())
}

async fn save(app: &AppHandle, round: &mut Round) -> Result<(), String> {
    round.updated_ms = now_ms();
    let state = app.state::<Mutex<AppRuntime>>();
    let repositories = crate::telegram_repositories(&state)?;
    let data_json =
        serde_json::to_string(&*round).map_err(|_| "the check-in could not be saved".to_owned())?;
    repositories
        .store_check_in_round(&wall_e_storage::StoredCheckInRound {
            id: round.id.clone(),
            task_id: TaskId::new(round.task_id.clone())
                .map_err(|_| "the check-in task is invalid".to_owned())?,
            account_id: AccountId::new(round.account_id.clone())
                .map_err(|_| "the check-in account is invalid".to_owned())?,
            status: round.status.as_str().to_owned(),
            data_json,
            started_at_ms: round.started_ms,
            updated_at_ms: round.updated_ms,
        })
        .await
        .map_err(|error| format!("the check-in could not be saved: {error}"))?;
    if let Ok(mut rounds) = app.state::<CheckIns>().rounds.lock() {
        rounds.insert(round.id.clone(), round.clone());
    }
    let _ = app.emit(CHECK_IN_EVENT, round.clone());
    Ok(())
}

/// Shared state a round needs, read once.
struct Context {
    ai: std::sync::Arc<Mutex<crate::AiRuntime>>,
    gate: std::sync::Arc<wall_e_runtime::AutomationGate>,
    access: crate::ai_connections::TelegramAiAccess,
    notifications: bool,
}

fn context(app: &AppHandle) -> Result<Context, String> {
    let state = app.state::<Mutex<AppRuntime>>();
    let (ai, gate, notifications) = {
        let runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
        (
            runtime.ai.clone(),
            runtime.service.execution_gate(),
            runtime.service.settings().notifications_enabled,
        )
    };
    let access = ai
        .lock()
        .map(|runtime| runtime.store.telegram.clone())
        .map_err(|_| "AI state is unavailable".to_owned())?;
    Ok(Context { ai, gate, access, notifications })
}

fn handle(app: &AppHandle) -> Result<crate::TelegramAuthorizationHandle, String> {
    crate::telegram_client_gate(&app.state::<Mutex<AppRuntime>>())
}

fn ids(account: &str, chat: &str) -> Result<(AccountId, RemoteId), String> {
    Ok((
        AccountId::new(account.to_owned()).map_err(|_| "account is invalid".to_owned())?,
        RemoteId::new(chat.to_owned()).map_err(|_| "chat is invalid".to_owned())?,
    ))
}

async fn owner(app: &AppHandle, account_id: &AccountId) -> Result<Owner, String> {
    let info =
        handle(app)?.account_info(account_id).await.map_err(crate::map_telegram_transport_error)?;
    let user_id = info
        .user_id
        .as_str()
        .parse::<i64>()
        .map_err(|_| "the account's user ID is invalid".to_owned())?;
    Ok(Owner { user_id, username: info.username })
}

/// Fails closed unless the owner is creator or administrator of the group.
pub(crate) async fn ensure_group_admin(
    app: &AppHandle,
    account_id: &AccountId,
    chat_id: &RemoteId,
) -> Result<(), String> {
    let handle = handle(app)?;
    let chat =
        handle.get_chat(account_id, chat_id).await.map_err(crate::map_telegram_transport_error)?;
    if chat.kind != wall_e_core::models::ChatKind::Group {
        return Err("check-ins work only in groups, not in channels".to_owned());
    }
    let role = handle
        .own_chat_role(account_id, chat_id)
        .await
        .map_err(crate::map_telegram_transport_error)?;
    if !role.is_owner_or_admin() {
        return Err("you must be the owner or an administrator of the group".to_owned());
    }
    Ok(())
}

/// Whether a one-to-one chat with this person exists and has history (no
/// cold messages to strangers).
async fn direct_chat_ready(
    app: &AppHandle,
    account_id: &AccountId,
    user_id: i64,
) -> Result<(), String> {
    let handle = handle(app)?;
    let chat = RemoteId::new(user_id.to_string()).map_err(|_| "chat is invalid".to_owned())?;
    let person = handle
        .is_private_chat_with_person(account_id, &chat)
        .await
        .map_err(crate::map_telegram_transport_error)?;
    if !person {
        return Err("not a one-to-one chat with a person".to_owned());
    }
    let history = handle
        .list_chat_history(account_id, &chat, None)
        .await
        .map_err(crate::map_telegram_transport_error)?;
    if history.is_empty() {
        return Err("no earlier messages with this person".to_owned());
    }
    Ok(())
}

/// The members of a group the owner may choose from (ADR-0037), without the
/// owner. Refused unless the owner administers the group.
pub(crate) async fn group_members(
    app: &AppHandle,
    account_id: &str,
    chat_id: &str,
) -> Result<Vec<wall_e_adapter_telegram::TelegramChatMember>, String> {
    let (account_id, chat_id) = ids(account_id, chat_id)?;
    if !crate::telegram_auto_reply::is_group_chat_id(chat_id.as_str()) {
        return Err("choose a group".to_owned());
    }
    ensure_group_admin(app, &account_id, &chat_id).await?;
    let me = owner(app, &account_id).await?;
    let mut members = handle(app)?
        .list_chat_members(&account_id, &chat_id)
        .await
        .map_err(crate::map_telegram_transport_error)?;
    members.retain(|member| member.user_id != me.user_id);
    members.sort_by(|a, b| a.is_bot.cmp(&b.is_bot).then_with(|| a.name.cmp(&b.name)));
    Ok(members)
}

/// Checks a check-in task before it is saved (ADR-0037 point 2).
pub(crate) async fn validate_task(app: &AppHandle, action: &TaskAction) -> Result<(), String> {
    let TaskAction::TelegramCheckIn { account_id, delivery, recipients, message, .. } = action
    else {
        return Ok(());
    };
    if message.trim().is_empty() {
        let access = context(app)?.access;
        if !access.enabled {
            return Err("the AI writes this message: turn on Telegram AI access on the AI page, \
                        or type the message yourself"
                .to_owned());
        }
    }
    match delivery {
        CheckInDelivery::Group { chat_id, .. } => {
            let chat = RemoteId::new(chat_id.clone()).map_err(|_| "chat is invalid".to_owned())?;
            ensure_group_admin(app, account_id, &chat).await
        }
        CheckInDelivery::Direct => {
            for recipient in recipients {
                direct_chat_ready(app, account_id, recipient.user_id)
                    .await
                    .map_err(|error| format!("{}: {error}", recipient.name))?;
            }
            Ok(())
        }
    }
}

/// History of a chat back to `since_ms` (bounded).
async fn history_since(
    app: &AppHandle,
    account_id: &AccountId,
    chat_id: &RemoteId,
    since_ms: i64,
) -> Result<Vec<TelegramMessage>, String> {
    let handle = handle(app)?;
    let mut all: Vec<TelegramMessage> = Vec::new();
    let mut from: Option<RemoteId> = None;
    for _ in 0..HISTORY_PAGES {
        let page = handle
            .list_chat_history(account_id, chat_id, from.as_ref())
            .await
            .map_err(crate::map_telegram_transport_error)?;
        let oldest = page.iter().min_by_key(|message| message.timestamp_ms).cloned();
        let done = page.is_empty()
            || oldest.as_ref().is_none_or(|message| message.timestamp_ms < since_ms)
            || oldest.as_ref().map(|m| &m.message_id) == from.as_ref();
        for message in page {
            if message.timestamp_ms >= since_ms
                && !all.iter().any(|known| known.message_id == message.message_id)
            {
                all.push(message);
            }
        }
        if done {
            break;
        }
        from = oldest.map(|message| message.message_id);
    }
    Ok(all)
}

/// Our own messages sent in a chat since `since_ms` (Telegram stores times
/// in whole seconds).
async fn own_messages_since(
    app: &AppHandle,
    account_id: &AccountId,
    chat_id: &RemoteId,
    since_ms: i64,
) -> Result<Vec<String>, String> {
    tokio::time::sleep(SETTLE).await;
    let since = since_ms - since_ms.rem_euclid(1_000) - 1_000;
    let mut own: Vec<TelegramMessage> = history_since(app, account_id, chat_id, since)
        .await?
        .into_iter()
        .filter(|message| message.outgoing)
        .collect();
    own.sort_by_key(|message| message.timestamp_ms);
    Ok(own.into_iter().map(|message| message.message_id.as_str().to_owned()).collect())
}

/// Writes the check-in or a reminder: the AI from the goal (when allowed),
/// or `fallback`.
async fn write_text(
    context: &Context,
    messages: Vec<AiMessage>,
    fallback: Option<&str>,
) -> Result<String, String> {
    let marker = context.access.auto_reply.marker;
    if context.access.enabled {
        match crate::run_ai_request(&context.ai, None, messages).await {
            Ok(completion) => {
                if let Some(text) = prepare_reply_text(&completion.text, marker) {
                    return Ok(text);
                }
            }
            Err(error) if fallback.is_none() => return Err(String::from(error)),
            Err(_) => {}
        }
    }
    match fallback {
        Some(text) => {
            prepare_reply_text(text, marker).ok_or_else(|| "the message is empty".to_owned())
        }
        None => Err("the AI did not write the message".to_owned()),
    }
}

/// Starts a round for a due check-in task (called by the scheduler).
pub(crate) async fn start(
    app: &AppHandle,
    task_id: &TaskId,
    task_name: String,
    action: &TaskAction,
) -> Result<(), String> {
    let TaskAction::TelegramCheckIn {
        account_id,
        delivery,
        recipients,
        goal,
        message,
        check_after_minutes,
        reminders,
        reminder_interval_minutes,
        answer_rule,
        close_after_hours,
    } = action
    else {
        return Err("not a check-in task".to_owned());
    };
    ensure_loaded(app).await?;
    let check_ins = app.state::<CheckIns>();
    let _busy = check_ins.busy.lock().await;
    // Daily runs never overlap: an open round of this task closes first.
    for mut previous in check_ins.open().into_iter().filter(|r| r.task_id == task_id.as_str()) {
        refresh(app, &mut previous).await;
        close(app, &mut previous, RoundStatus::Closed, "a new round started").await;
    }
    let context = context(app)?;
    if !context.gate.permits_execution() {
        return Err("automation is paused or stopped; resume it on the Automation page".to_owned());
    }
    let started = now_ms();
    let mut round = Round {
        id: new_round_id()?,
        task_id: task_id.as_str().to_owned(),
        task_name,
        account_id: account_id.as_str().to_owned(),
        delivery: delivery.clone(),
        goal: goal.clone(),
        answer_rule: *answer_rule,
        status: RoundStatus::Open,
        text: None,
        started_ms: started,
        closes_ms: started + i64::from(*close_after_hours) * HOUR_MS,
        next_check_ms: Some(started + i64::from(*check_after_minutes) * MINUTE_MS),
        reminders: *reminders,
        reminders_done: 0,
        reminder_interval_minutes: *reminder_interval_minutes,
        group_message_ids: Vec::new(),
        recipients: recipients
            .iter()
            .map(|recipient| RoundRecipient {
                user_id: recipient.user_id,
                name: recipient.name.clone(),
                sent_message_id: None,
                read: ReadState::Unknown,
                answered_ms: None,
                answer_message_id: None,
                answer_text: None,
                reminders_sent: 0,
                error: None,
            })
            .collect(),
        log: Vec::new(),
        error: None,
        closed_ms: None,
        updated_ms: started,
    };
    // Recorded before anything is sent, so a crash cannot hide a started round.
    save(app, &mut round).await?;
    match deliver(app, &context, &mut round, message).await {
        Ok(()) => {
            save(app, &mut round).await?;
            Ok(())
        }
        Err(error) => {
            round.error = Some(error.clone());
            round.push_log(now_ms(), format!("not sent: {error}"));
            close(app, &mut round, RoundStatus::Failed, "the check-in was not sent").await;
            Err(error)
        }
    }
}

async fn deliver(
    app: &AppHandle,
    context: &Context,
    round: &mut Round,
    message: &str,
) -> Result<(), String> {
    let language = context.access.decisions.language.clone();
    let text = if message.trim().is_empty() {
        if !context.access.enabled {
            return Err("Telegram AI access is turned off on the AI page".to_owned());
        }
        write_text(context, opening_messages(&round.goal, &language), None).await?
    } else {
        prepare_reply_text(message, context.access.auto_reply.marker)
            .ok_or_else(|| "the message is empty".to_owned())?
    };
    if !context.gate.permits_execution() {
        return Err("automation was paused before sending".to_owned());
    }
    round.text = Some(text.clone());
    let account_id =
        AccountId::new(round.account_id.clone()).map_err(|_| "account is invalid".to_owned())?;
    let replies = app.state::<AutoReplies>();
    match round.delivery.clone() {
        CheckInDelivery::Group { chat_id, .. } => {
            let chat = RemoteId::new(chat_id).map_err(|_| "chat is invalid".to_owned())?;
            ensure_group_admin(app, &account_id, &chat).await?;
            let key = crate::ai_connections::TelegramAiAccess::chat_key(
                account_id.as_str(),
                chat.as_str(),
            );
            let _turn = replies.chat_turn(&key).await.map_err(ToOwned::to_owned)?;
            replies.reserve(&key, now_ms()).map_err(ToOwned::to_owned)?;
            let people: Vec<(i64, String)> =
                round.recipients.iter().map(|r| (r.user_id, r.name.clone())).collect();
            let sent_at = now_ms();
            let handle = handle(app)?;
            for (index, chunk) in mention_chunks(&people).iter().enumerate() {
                let body = if index == 0 { text.as_str() } else { "" };
                let (full, spans) = compose_mentions(body, chunk);
                handle
                    .send_text_with_mentions(&account_id, &chat, &full, &spans, None)
                    .await
                    .map_err(crate::map_telegram_transport_error)?;
                tokio::time::sleep(DIRECT_SEND_GAP).await;
            }
            round.group_message_ids = own_messages_since(app, &account_id, &chat, sent_at).await?;
            if round.group_message_ids.is_empty() {
                round.push_log(now_ms(), "sent; the message ID is not known yet");
            }
            round.push_log(now_ms(), format!("posted, mentioning {} people", people.len()));
        }
        CheckInDelivery::Direct => {
            let handle = handle(app)?;
            let mut delivered = 0;
            for index in 0..round.recipients.len() {
                if !context.gate.permits_execution() {
                    round.recipients[index].error = Some("automation was paused".to_owned());
                    continue;
                }
                let user_id = round.recipients[index].user_id;
                let result = async {
                    direct_chat_ready(app, &account_id, user_id).await?;
                    let chat = RemoteId::new(user_id.to_string())
                        .map_err(|_| "chat is invalid".to_owned())?;
                    let key = crate::ai_connections::TelegramAiAccess::chat_key(
                        account_id.as_str(),
                        chat.as_str(),
                    );
                    let _turn = replies.chat_turn(&key).await.map_err(ToOwned::to_owned)?;
                    replies.reserve(&key, now_ms()).map_err(ToOwned::to_owned)?;
                    let sent_at = now_ms();
                    handle
                        .send_text(&account_id, &chat, &text, None)
                        .await
                        .map_err(crate::map_telegram_transport_error)?;
                    own_messages_since(app, &account_id, &chat, sent_at).await
                }
                .await;
                match result {
                    Ok(own) => {
                        round.recipients[index].sent_message_id = own.last().cloned();
                        delivered += 1;
                    }
                    Err(error) => round.recipients[index].error = Some(error),
                }
                tokio::time::sleep(DIRECT_SEND_GAP).await;
            }
            if delivered == 0 {
                return Err("the check-in reached nobody".to_owned());
            }
            round.push_log(
                now_ms(),
                format!("sent to {delivered} of {} people", round.recipients.len()),
            );
        }
    }
    Ok(())
}

/// Re-reads answers and read marks from Telegram (best effort: a failure
/// leaves the round as it was and is logged).
async fn refresh(app: &AppHandle, round: &mut Round) {
    if let Err(error) = refresh_inner(app, round).await {
        round.push_log(now_ms(), format!("could not check answers: {error}"));
    }
}

async fn refresh_inner(app: &AppHandle, round: &mut Round) -> Result<(), String> {
    let account_id =
        AccountId::new(round.account_id.clone()).map_err(|_| "account is invalid".to_owned())?;
    let me = owner(app, &account_id).await?;
    let handle = handle(app)?;
    match round.group_chat().map(ToOwned::to_owned) {
        Some(chat_id) => {
            let chat = RemoteId::new(chat_id).map_err(|_| "chat is invalid".to_owned())?;
            let history = history_since(app, &account_id, &chat, round.started_ms - 1_000).await?;
            if round.group_message_ids.is_empty() {
                let mut own: Vec<&TelegramMessage> =
                    history.iter().filter(|message| message.outgoing).collect();
                own.sort_by_key(|message| message.timestamp_ms);
                round.group_message_ids =
                    own.first().map(|m| vec![m.message_id.as_str().to_owned()]).unwrap_or_default();
            }
            record_answers(round, &me, &history);
            if let Some(first) = round.group_message_ids.first().cloned()
                && let Ok(message_id) = RemoteId::new(first)
                && let Ok(viewers) = handle.message_viewers(&account_id, &chat, &message_id).await
            {
                for recipient in &mut round.recipients {
                    if viewers.contains(&recipient.user_id) {
                        recipient.read = ReadState::Read;
                    }
                }
            }
        }
        None => {
            for index in 0..round.recipients.len() {
                if round.recipients[index].error.is_some() {
                    continue;
                }
                let chat = RemoteId::new(round.recipients[index].user_id.to_string())
                    .map_err(|_| "chat is invalid".to_owned())?;
                let history =
                    history_since(app, &account_id, &chat, round.started_ms - 1_000).await?;
                let recipient = &mut round.recipients[index];
                if recipient.sent_message_id.is_none() {
                    let mut own: Vec<&TelegramMessage> =
                        history.iter().filter(|message| message.outgoing).collect();
                    own.sort_by_key(|message| message.timestamp_ms);
                    recipient.sent_message_id =
                        own.first().map(|m| m.message_id.as_str().to_owned());
                }
                if let (Some(sent), Ok(read_up_to)) = (
                    recipient.sent_message_id.as_ref().and_then(|id| id.parse::<i64>().ok()),
                    handle.last_read_outbox_message_id(&account_id, &chat).await,
                ) && recipient.read != ReadState::Read
                {
                    recipient.read =
                        if read_up_to >= sent { ReadState::Read } else { ReadState::NotRead };
                }
                record_answers(round, &me, &history);
            }
        }
    }
    Ok(())
}

/// Sends one reminder to everyone still waiting. Returns how many were
/// reminded.
async fn remind(app: &AppHandle, round: &mut Round, number: u8) -> Result<usize, String> {
    let context = context(app)?;
    if !context.gate.permits_execution() {
        return Err("automation is paused or stopped".to_owned());
    }
    let waiting: Vec<usize> =
        (0..round.recipients.len()).filter(|index| round.recipients[*index].waiting()).collect();
    if waiting.is_empty() {
        return Ok(0);
    }
    let language = context.access.decisions.language.clone();
    let template = texts(&language).reminder;
    let text =
        write_text(&context, reminder_messages(&round.goal, number, &language), Some(template))
            .await?;
    let account_id =
        AccountId::new(round.account_id.clone()).map_err(|_| "account is invalid".to_owned())?;
    let replies = app.state::<AutoReplies>();
    let handle = handle(app)?;
    let mut reminded = 0;
    match round.group_chat().map(ToOwned::to_owned) {
        Some(chat_id) => {
            let chat = RemoteId::new(chat_id).map_err(|_| "chat is invalid".to_owned())?;
            ensure_group_admin(app, &account_id, &chat).await?;
            let key = crate::ai_connections::TelegramAiAccess::chat_key(
                account_id.as_str(),
                chat.as_str(),
            );
            let _turn = replies.chat_turn(&key).await.map_err(ToOwned::to_owned)?;
            replies.reserve(&key, now_ms()).map_err(ToOwned::to_owned)?;
            let people: Vec<(i64, String)> = waiting
                .iter()
                .map(|index| {
                    let recipient = &round.recipients[*index];
                    (recipient.user_id, recipient.name.clone())
                })
                .collect();
            let reply_to =
                round.group_message_ids.first().and_then(|id| RemoteId::new(id.clone()).ok());
            let sent_at = now_ms();
            for (index, chunk) in mention_chunks(&people).iter().enumerate() {
                let body = if index == 0 { text.as_str() } else { "" };
                let (full, spans) = compose_mentions(body, chunk);
                handle
                    .send_text_with_mentions(&account_id, &chat, &full, &spans, reply_to.as_ref())
                    .await
                    .map_err(crate::map_telegram_transport_error)?;
                tokio::time::sleep(DIRECT_SEND_GAP).await;
            }
            for id in own_messages_since(app, &account_id, &chat, sent_at).await? {
                if !round.group_message_ids.contains(&id) {
                    round.group_message_ids.push(id);
                }
            }
            for index in &waiting {
                round.recipients[*index].reminders_sent += 1;
            }
            reminded = waiting.len();
        }
        None => {
            for index in waiting {
                if !context.gate.permits_execution() {
                    break;
                }
                let recipient = &round.recipients[index];
                let chat = RemoteId::new(recipient.user_id.to_string())
                    .map_err(|_| "chat is invalid".to_owned())?;
                let reply_to =
                    recipient.sent_message_id.clone().and_then(|id| RemoteId::new(id).ok());
                let key = crate::ai_connections::TelegramAiAccess::chat_key(
                    account_id.as_str(),
                    chat.as_str(),
                );
                let sent = async {
                    let _turn = replies.chat_turn(&key).await.map_err(ToOwned::to_owned)?;
                    replies.reserve(&key, now_ms()).map_err(ToOwned::to_owned)?;
                    handle
                        .send_text(&account_id, &chat, &text, reply_to.as_ref())
                        .await
                        .map_err(crate::map_telegram_transport_error)
                }
                .await;
                match sent {
                    Ok(()) => {
                        round.recipients[index].reminders_sent += 1;
                        reminded += 1;
                    }
                    Err(error) => {
                        let name = round.recipients[index].name.clone();
                        round.push_log(now_ms(), format!("reminder to {name} failed: {error}"));
                    }
                }
                tokio::time::sleep(DIRECT_SEND_GAP).await;
            }
        }
    }
    Ok(reminded)
}

/// Closes a round, stores it and tells the owner.
async fn close(app: &AppHandle, round: &mut Round, status: RoundStatus, detail: &str) {
    let now = now_ms();
    round.status = status;
    round.closed_ms = Some(now);
    round.next_check_ms = None;
    round.push_log(now, detail);
    let _ = save(app, round).await;
    report(app, round).await;
}

async fn report(app: &AppHandle, round: &Round) {
    let Ok(context) = context(app) else {
        return;
    };
    let settings = &context.access.decisions;
    if context.notifications {
        let t = texts(&settings.language);
        let headline = if round.status == RoundStatus::Failed { t.failed } else { t.finished };
        use tauri_plugin_notification::NotificationExt;
        let _ = app
            .notification()
            .builder()
            .title("WALL-E")
            .body(format!(
                "{}: {headline} ({}/{})",
                clip(round.title(), 60),
                round.answered_count(),
                round.recipients.len()
            ))
            .show();
    }
    if settings.enabled
        && !settings.targets.is_empty()
        && let Ok(account_id) = AccountId::new(round.account_id.clone())
    {
        let text = report_text(round, &settings.language);
        let _ = crate::telegram_decisions::notify_owner(app, &account_id, settings, &text).await;
    }
}

/// Every minute: due checks, reminders and closing.
pub(crate) fn spawn_ticker(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(TICK).await;
            if ensure_loaded(&app).await.is_err() {
                continue;
            }
            let check_ins = app.state::<CheckIns>();
            let _busy = check_ins.busy.lock().await;
            for round in check_ins.open() {
                tick(&app, round).await;
            }
        }
    });
}

async fn tick(app: &AppHandle, mut round: Round) {
    let now = now_ms();
    let due = round.next_check_ms.is_some_and(|due| now >= due) || now >= round.closes_ms;
    if !due {
        return;
    }
    let gate_open = context(app).is_ok_and(|context| context.gate.permits_execution());
    refresh(app, &mut round).await;
    match next_step(&round, now) {
        CheckStep::Wait => {
            let _ = save(app, &mut round).await;
        }
        CheckStep::Close => {
            let detail = if round.everyone_answered() {
                "everyone answered"
            } else {
                "the round's time is up"
            };
            close(app, &mut round, RoundStatus::Closed, detail).await;
        }
        CheckStep::Checked => {
            round.next_check_ms = None;
            round.push_log(now, format!("checked: {} answered", round.answered_count()));
            let _ = save(app, &mut round).await;
        }
        CheckStep::Remind { next_ms } => {
            if !gate_open {
                // Paused: the check stays due and runs once after resuming.
                let _ = save(app, &mut round).await;
                return;
            }
            let number = round.reminders_done + 1;
            match remind(app, &mut round, number).await {
                Ok(count) => {
                    round.push_log(now_ms(), format!("reminder {number} sent to {count} people"))
                }
                Err(error) => {
                    round.push_log(now_ms(), format!("reminder {number} failed: {error}"))
                }
            }
            round.reminders_done = number;
            round.next_check_ms = next_ms;
            let _ = save(app, &mut round).await;
        }
    }
}

/// Marks answers from new incoming messages as they arrive.
pub(crate) fn offer(app: &AppHandle, batch: &TelegramIncomingMessages) {
    let account = batch.account_id.clone();
    let messages: Vec<TelegramMessage> =
        batch.messages.iter().filter(|message| !message.outgoing).cloned().collect();
    if messages.is_empty() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if ensure_loaded(&app).await.is_err() {
            return;
        }
        let check_ins = app.state::<CheckIns>();
        let rounds: Vec<Round> = check_ins
            .open()
            .into_iter()
            .filter(|round| round.account_id == account.as_str())
            .collect();
        if rounds.is_empty() {
            return;
        }
        let Ok(me) = owner(&app, &account).await else {
            return;
        };
        let _busy = check_ins.busy.lock().await;
        for round in rounds {
            // Re-read under the lock: a tick may have changed it.
            let Some(mut round) = check_ins.get(&round.id) else { continue };
            if round.status == RoundStatus::Open && record_answers(&mut round, &me, &messages) {
                let _ = save(&app, &mut round).await;
            }
        }
    });
}

pub(crate) async fn list(app: &AppHandle) -> Result<Vec<Round>, String> {
    ensure_loaded(app).await?;
    Ok(app.state::<CheckIns>().list())
}

/// The owner closes a round now; it is checked once more and reported.
pub(crate) async fn close_now(app: &AppHandle, id: &str) -> Result<Round, String> {
    ensure_loaded(app).await?;
    let check_ins = app.state::<CheckIns>();
    let _busy = check_ins.busy.lock().await;
    let mut round = check_ins.get(id).ok_or_else(|| "the check-in was not found".to_owned())?;
    if round.status != RoundStatus::Open {
        return Ok(round);
    }
    refresh(app, &mut round).await;
    close(app, &mut round, RoundStatus::Closed, "closed by you").await;
    Ok(round)
}

/// The owner asks for one extra reminder to the people still waiting.
pub(crate) async fn remind_now(app: &AppHandle, id: &str) -> Result<Round, String> {
    ensure_loaded(app).await?;
    let check_ins = app.state::<CheckIns>();
    let _busy = check_ins.busy.lock().await;
    let mut round = check_ins.get(id).ok_or_else(|| "the check-in was not found".to_owned())?;
    if round.status != RoundStatus::Open {
        return Err("this check-in is closed".to_owned());
    }
    refresh(app, &mut round).await;
    let number = round.reminders_done.saturating_add(1);
    let count = remind(app, &mut round, number).await?;
    round.push_log(now_ms(), format!("reminder sent by you to {count} people"));
    save(app, &mut round).await?;
    Ok(round)
}

/// The owner deletes a round (for example a test). An open round simply
/// stops: nothing more is sent and no report is made.
pub(crate) async fn delete_round(app: &AppHandle, id: &str) -> Result<(), String> {
    ensure_loaded(app).await?;
    let check_ins = app.state::<CheckIns>();
    let _busy = check_ins.busy.lock().await;
    let state = app.state::<Mutex<AppRuntime>>();
    let repositories = crate::telegram_repositories(&state)?;
    repositories
        .delete_check_in_round(id)
        .await
        .map_err(|error| format!("the check-in could not be deleted: {error}"))?;
    if let Ok(mut rounds) = check_ins.rounds.lock() {
        rounds.remove(id);
    }
    Ok(())
}

/// A deleted task takes its rounds with it (storage cascades); the copies in
/// memory are dropped so they stop and disappear from the list.
pub(crate) async fn forget_task(app: &AppHandle, task_id: &str) {
    let check_ins = app.state::<CheckIns>();
    let _busy = check_ins.busy.lock().await;
    if let Ok(mut rounds) = check_ins.rounds.lock() {
        rounds.retain(|_, round| round.task_id != task_id);
    }
}

#[cfg(test)]
mod tests {
    use wall_e_adapter_telegram::{TelegramMentionSpan, TelegramMessageKind};

    use super::*;

    const OWNER: Owner = Owner { user_id: 1, username: None };

    fn message(
        id: u32,
        chat: &str,
        sender: i64,
        at_ms: i64,
        reply_to: Option<&str>,
        mentions_owner: bool,
    ) -> TelegramMessage {
        TelegramMessage {
            message_id: RemoteId::new(id.to_string()).unwrap(),
            chat_id: RemoteId::new(chat).unwrap(),
            sender_id: RemoteId::new(sender.to_string()).unwrap(),
            text: wall_e_core::value_objects::MessageBody::new(format!("answer {id}")).unwrap(),
            timestamp_ms: at_ms,
            outgoing: sender == 1,
            kind: TelegramMessageKind::Text,
            media_name: None,
            media: None,
            reply_to_message_id: reply_to.map(|to| RemoteId::new(to).unwrap()),
            mentions: TelegramMentions {
                user_ids: if mentions_owner { vec![1] } else { Vec::new() },
                usernames: Vec::new(),
            },
        }
    }

    fn recipient(user_id: i64, name: &str) -> RoundRecipient {
        RoundRecipient {
            user_id,
            name: name.to_owned(),
            sent_message_id: None,
            read: ReadState::Unknown,
            answered_ms: None,
            answer_message_id: None,
            answer_text: None,
            reminders_sent: 0,
            error: None,
        }
    }

    fn group_round(rule: CheckInAnswerRule) -> Round {
        Round {
            id: "r".to_owned(),
            task_id: "t".to_owned(),
            task_name: "Daily".to_owned(),
            account_id: "telegram-a".to_owned(),
            delivery: CheckInDelivery::Group {
                chat_id: "-100500".to_owned(),
                chat_title: "Jamoa".to_owned(),
            },
            goal: "Hisobot".to_owned(),
            answer_rule: rule,
            status: RoundStatus::Open,
            text: Some("Hisobot yuboring".to_owned()),
            started_ms: 1_000_000,
            closes_ms: 1_000_000 + 20 * HOUR_MS,
            next_check_ms: Some(1_000_000 + 3 * HOUR_MS),
            reminders: 2,
            reminders_done: 0,
            reminder_interval_minutes: 120,
            group_message_ids: vec!["500".to_owned()],
            recipients: vec![
                recipient(11, "Aziz"),
                recipient(12, "Dilnoza"),
                recipient(13, "Olim"),
            ],
            log: Vec::new(),
            error: None,
            closed_ms: None,
            updated_ms: 0,
        }
    }

    #[test]
    fn group_answers_follow_the_rule() {
        let history = vec![
            message(501, "-100500", 11, 1_100_000, Some("500"), false),
            message(502, "-100500", 12, 1_200_000, None, true),
            message(503, "-100500", 13, 1_300_000, None, false),
            // Before the round: does not count.
            message(400, "-100500", 13, 900_000, Some("500"), false),
        ];
        let mut any = group_round(CheckInAnswerRule::ReplyOrMessage);
        assert!(record_answers(&mut any, &OWNER, &history));
        let answered: Vec<bool> = any.recipients.iter().map(RoundRecipient::answered).collect();
        assert_eq!(answered, vec![true, true, false]);
        assert_eq!(any.recipients[0].answer_text.as_deref(), Some("answer 501"));
        assert_eq!(any.recipients[0].read, ReadState::Read);
        // Recording again changes nothing.
        assert!(!record_answers(&mut any, &OWNER, &history));

        let mut reply_only = group_round(CheckInAnswerRule::ReplyOnly);
        record_answers(&mut reply_only, &OWNER, &history);
        let answered: Vec<bool> =
            reply_only.recipients.iter().map(RoundRecipient::answered).collect();
        assert_eq!(answered, vec![true, false, false], "a mention alone is not a reply");
    }

    #[test]
    fn other_chats_and_the_owner_never_count() {
        let mut round = group_round(CheckInAnswerRule::ReplyOrMessage);
        let elsewhere = vec![
            message(601, "-100999", 11, 1_100_000, Some("500"), true),
            message(602, "-100500", 1, 1_100_000, Some("500"), true),
        ];
        assert!(!record_answers(&mut round, &OWNER, &elsewhere));
    }

    #[test]
    fn direct_answers_are_any_later_message_in_that_chat() {
        let mut round = group_round(CheckInAnswerRule::ReplyOrMessage);
        round.delivery = CheckInDelivery::Direct;
        round.recipients[0].sent_message_id = Some("70".to_owned());
        round.recipients[1].sent_message_id = Some("80".to_owned());
        round.recipients[2].error = Some("no chat".to_owned());
        let history = vec![
            message(71, "11", 11, 1_100_000, None, false),
            // Dilnoza wrote in Aziz's chat? Impossible in practice; the chat
            // must match the recipient anyway.
            message(72, "11", 12, 1_100_000, None, false),
        ];
        record_answers(&mut round, &OWNER, &history);
        assert!(round.recipients[0].answered());
        assert!(!round.recipients[1].answered());
        let mut strict = round.clone();
        strict.recipients[0] = recipient(11, "Aziz");
        strict.recipients[0].sent_message_id = Some("70".to_owned());
        strict.answer_rule = CheckInAnswerRule::ReplyOnly;
        record_answers(&mut strict, &OWNER, &history);
        assert!(!strict.recipients[0].answered(), "not a reply to the check-in");
        record_answers(&mut strict, &OWNER, &[message(73, "11", 11, 1_200_000, Some("70"), false)]);
        assert!(strict.recipients[0].answered());
    }

    #[test]
    fn checks_remind_then_close_without_bursts() {
        let mut round = group_round(CheckInAnswerRule::ReplyOrMessage);
        let check = round.next_check_ms.unwrap();
        assert_eq!(next_step(&round, check - 1), CheckStep::Wait);
        // First reminder at the check time, the next one interval later.
        let late = check + 5 * HOUR_MS;
        assert_eq!(
            next_step(&round, late),
            CheckStep::Remind { next_ms: Some(late + 120 * MINUTE_MS) },
            "a missed check runs once and spaces the next from now"
        );
        round.reminders_done = 1;
        round.next_check_ms = Some(check + 2 * HOUR_MS);
        assert_eq!(next_step(&round, check + 2 * HOUR_MS), CheckStep::Remind { next_ms: None });
        round.reminders_done = 2;
        assert_eq!(next_step(&round, check + 4 * HOUR_MS), CheckStep::Checked);
        assert_eq!(next_step(&round, round.closes_ms), CheckStep::Close);
        let mut done = group_round(CheckInAnswerRule::ReplyOrMessage);
        for recipient in &mut done.recipients {
            recipient.answered_ms = Some(1);
        }
        assert_eq!(next_step(&done, 0), CheckStep::Close, "everyone answered");
        done.status = RoundStatus::Closed;
        assert_eq!(next_step(&done, i64::MAX), CheckStep::Wait);
        let mut none = group_round(CheckInAnswerRule::ReplyOrMessage);
        none.reminders = 0;
        assert_eq!(next_step(&none, check), CheckStep::Checked);
    }

    #[test]
    fn a_reminder_never_lands_after_the_round_closes() {
        let mut round = group_round(CheckInAnswerRule::ReplyOrMessage);
        round.closes_ms = round.next_check_ms.unwrap() + 60 * MINUTE_MS;
        assert_eq!(
            next_step(&round, round.next_check_ms.unwrap()),
            CheckStep::Remind { next_ms: None }
        );
    }

    #[test]
    fn mentions_are_split_into_messages_of_twenty() {
        let people: Vec<(i64, String)> = (1..=45).map(|id| (id, format!("P{id}"))).collect();
        let chunks = mention_chunks(&people);
        assert_eq!(chunks.iter().map(Vec::len).collect::<Vec<_>>(), vec![20, 20, 5]);
        let (text, spans) = compose_mentions("Ish:", &chunks[2]);
        assert_eq!(text, "Ish:\n\n@P41, @P42, @P43, @P44, @P45");
        assert_eq!(spans.len(), 5);
        assert_eq!(spans[0], TelegramMentionSpan { offset: 6, length: 4, user_id: 41 });
        assert_eq!(spans[1], TelegramMentionSpan { offset: 12, length: 4, user_id: 42 });
        let (only, _) = compose_mentions("", &chunks[2][..1]);
        assert_eq!(only, "@P41");
        let named = vec![(7, "@Aziz".to_owned())];
        assert_eq!(compose_mentions("", &named).0, "@Aziz");
    }

    #[test]
    fn the_report_lists_everyone() {
        let mut round = group_round(CheckInAnswerRule::ReplyOrMessage);
        round.recipients[0].answered_ms = Some(1);
        round.recipients[0].answer_text = Some("Tayyor".to_owned());
        round.recipients[1].read = ReadState::Read;
        round.recipients[2].error = Some("blocked".to_owned());
        let text = report_text(&round, "uz");
        assert!(text.starts_with("WALL-E: Jamoa: tekshiruv tugadi — javob berdi 1/3"));
        assert!(text.contains("✅ Aziz: Tayyor"));
        assert!(text.contains("❌ Dilnoza: javob bermadi (o'qidi)"));
        assert!(text.contains("⚠️ Olim: yetkazilmadi (blocked)"));
        assert!(report_text(&round, "ru").contains("ответили 1/3"));
    }

    #[test]
    fn prompts_carry_only_the_owner_goal() {
        let opening = opening_messages("Hisobot yuboring", "uz");
        assert_eq!(opening.len(), 2);
        assert!(opening[0].content.contains("Uzbek"));
        assert!(opening[1].content.ends_with("Hisobot yuboring"));
        assert!(reminder_messages("x", 2, "ru")[1].content.contains("number 2"));
    }

    #[test]
    fn rounds_round_trip_through_json() {
        let round = group_round(CheckInAnswerRule::ReplyOnly);
        let json = serde_json::to_string(&round).unwrap();
        assert_eq!(serde_json::from_str::<Round>(&json).unwrap(), round);
    }
}
