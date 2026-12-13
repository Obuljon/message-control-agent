//! Owner decisions (ADR-0028): when an automatic reply would need the owner's
//! own decision, AI asks the owner at up to two Telegram targets, waits for
//! their answer, and then replies to the other person accordingly.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use wall_e_adapter_ai::{AiMessage, AiRole};
use wall_e_adapter_telegram::{TelegramMessage, TelegramNotifyTarget};
use wall_e_core::{AccountId, RemoteId};

use crate::AppRuntime;
use crate::ai_connections::DecisionSettings;
use crate::telegram_auto_reply::{AI_MARKER, prepare_reply_text};
use crate::telegram_lifecycle::TelegramIncomingMessages;

pub(crate) const DECISION_EVENT: &str = "telegram-decision";
const MAX_OPEN_DECISIONS: usize = 20;
const MAX_KEPT_DECISIONS: usize = 100;
const MAX_NOTIFICATIONS_PER_HOUR: usize = 30;
const DECISION_EXPIRY: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_QUESTION_CHARS: usize = 300;
const MAX_OPTIONS: usize = 4;
const MAX_OPTION_CHARS: usize = 80;
const MAX_QUOTE_CHARS: usize = 300;
const MAX_ANSWER_CHARS: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DecisionStatus {
    Open,
    Answered,
    Expired,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Decision {
    pub(crate) code: u32,
    pub(crate) account_id: String,
    pub(crate) chat_id: String,
    pub(crate) chat_title: String,
    pub(crate) quote: String,
    pub(crate) question: String,
    pub(crate) options: Vec<String>,
    pub(crate) created_ms: i64,
    pub(crate) status: DecisionStatus,
    pub(crate) answer: Option<String>,
    pub(crate) reply_text: Option<String>,
    pub(crate) detail: Option<String>,
}

/// What the AI returned for an automatic reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AiPlan {
    Reply(String),
    AskOwner { question: String, options: Vec<String> },
}

#[derive(Deserialize)]
struct RawPlan {
    action: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    question: Option<String>,
    #[serde(default)]
    options: Vec<String>,
}

fn clip(value: &str, max: usize) -> String {
    let cleaned: String =
        value.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let mut clipped: String = cleaned.chars().take(max).collect();
    if cleaned.chars().count() > max {
        clipped.push('…');
    }
    clipped
}

/// Reads the model's JSON plan. Text without any JSON object is treated as a
/// plain reply; malformed JSON is rejected so it is never sent to a person.
pub(crate) fn parse_ai_plan(output: &str) -> Option<AiPlan> {
    let trimmed = output.trim();
    let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) else {
        // Truncated JSON must never reach a person as text.
        if trimmed.starts_with('{') || trimmed.starts_with("```") {
            return None;
        }
        return (!trimmed.is_empty()).then(|| AiPlan::Reply(trimmed.to_owned()));
    };
    if end <= start {
        return None;
    }
    let raw: RawPlan = serde_json::from_str(&trimmed[start..=end]).ok()?;
    match raw.action.as_str() {
        "reply" => raw
            .text
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
            .map(AiPlan::Reply),
        "ask_owner" => {
            let question = clip(raw.question.as_deref()?, MAX_QUESTION_CHARS);
            if question.is_empty() {
                return None;
            }
            let options = raw
                .options
                .iter()
                .map(|option| clip(option, MAX_OPTION_CHARS))
                .filter(|option| !option.is_empty())
                .take(MAX_OPTIONS)
                .collect();
            Some(AiPlan::AskOwner { question, options })
        }
        _ => None,
    }
}

pub(crate) fn decision_instructions(settings: &DecisionSettings) -> String {
    let mut instructions = format!(
        "{}\n\nSome messages need the owner's own decision. Never decide these yourself: \
agreeing to meet or to a date or time, money (lending, paying, prices, debts), promises or \
commitments, sharing anyone's personal information or contacts, and anything you are not \
sure the owner would agree to.",
        crate::TELEGRAM_REPLY_INSTRUCTIONS
    );
    if !settings.rules.is_empty() {
        instructions.push_str("\nThe owner's own rules about what needs their decision:\n");
        instructions.push_str(&settings.rules);
    }
    instructions.push_str(
        "\n\nRespond with one JSON object only, no other text:\n\
{\"action\":\"reply\",\"text\":\"<the reply>\"}\n\
or, when the owner must decide:\n\
{\"action\":\"ask_owner\",\"question\":\"<what the owner must decide, short, in the \
conversation's language>\",\"options\":[\"<up to 4 short answer options>\"]}",
    );
    instructions
}

pub(crate) fn final_reply_instructions(question: &str, answer: &str) -> String {
    format!(
        "{}\n\nThe owner was asked: \"{question}\". The owner's decision: \"{answer}\". \
Write the next reply to the other person that conveys this decision naturally. Output only \
the reply text.",
        crate::TELEGRAM_REPLY_INSTRUCTIONS
    )
}

fn code_in(text: &str) -> Option<u32> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 1 < bytes.len() {
        if bytes[index] == b'#' && (bytes[index + 1] == b'D' || bytes[index + 1] == b'd') {
            let digits: String =
                text[index + 2..].chars().take_while(char::is_ascii_digit).take(9).collect();
            if let Ok(code) = digits.parse() {
                return Some(code);
            }
        }
        index += 1;
    }
    None
}

fn strip_code(text: &str, code: u32) -> String {
    let lower = text.to_owned();
    let mut result = lower.replace(&format!("#D{code}"), "");
    result = result.replace(&format!("#d{code}"), "");
    result.trim().trim_start_matches([':', '-', ',']).trim().to_owned()
}

/// Finds which open decision an owner message answers and the answer text.
/// Messages that WALL-E wrote itself are ignored.
pub(crate) fn match_answer(
    text: &str,
    replied_to_text: Option<&str>,
    open_codes: &[u32],
) -> Option<(u32, String)> {
    let text = text.trim();
    if text.is_empty() || text.starts_with(AI_MARKER) {
        return None;
    }
    let (code, answer) = if let Some(code) = code_in(text) {
        (code, strip_code(text, code))
    } else if let Some(code) = replied_to_text.and_then(code_in) {
        (code, text.to_owned())
    } else if let [only] = open_codes {
        (*only, text.to_owned())
    } else {
        return None;
    };
    if !open_codes.contains(&code) || answer.is_empty() {
        return None;
    }
    Some((code, clip(&answer, MAX_ANSWER_CHARS)))
}

/// "2" picks the second option; anything else is the owner's own words.
pub(crate) fn resolve_option(answer: &str, options: &[String]) -> String {
    answer
        .trim()
        .trim_end_matches(['.', ')'])
        .parse::<usize>()
        .ok()
        .and_then(|index| index.checked_sub(1))
        .and_then(|index| options.get(index).cloned())
        .unwrap_or_else(|| answer.trim().to_owned())
}

struct Texts {
    needed: &'static str,
    question: &'static str,
    how: &'static str,
    reminder: &'static str,
    waiting: &'static str,
    sent: &'static str,
    not_sent: &'static str,
}

fn texts(language: &str) -> Texts {
    match language {
        "ru" => Texts {
            needed: "Нужно ваше решение",
            question: "Вопрос",
            how: "Ответьте на это сообщение (reply) или напишите",
            reminder: "Напоминание",
            waiting: "ждёт вашего ответа",
            sent: "ответ отправлен в чат",
            not_sent: "ответ не отправлен",
        },
        "en" => Texts {
            needed: "Your decision is needed",
            question: "Question",
            how: "Reply to this message or write",
            reminder: "Reminder",
            waiting: "is waiting for your answer",
            sent: "reply sent to",
            not_sent: "reply not sent",
        },
        _ => Texts {
            needed: "Qaroringiz kerak",
            question: "Savol",
            how: "Shu xabarga reply qiling yoki yozing",
            reminder: "Eslatma",
            waiting: "javobingizni kutmoqda",
            sent: "javob yuborildi",
            not_sent: "javob yuborilmadi",
        },
    }
}

pub(crate) fn notification_text(decision: &Decision, language: &str) -> String {
    let t = texts(language);
    let mut text = format!(
        "{AI_MARKER} {} #D{}\n{}: \"{}\"\n{}: {}",
        t.needed, decision.code, decision.chat_title, decision.quote, t.question, decision.question
    );
    for (index, option) in decision.options.iter().enumerate() {
        text.push_str(&format!("\n{}) {option}", index + 1));
    }
    text.push_str(&format!("\n{}: #D{} …", t.how, decision.code));
    text
}

/// Shared decision state managed by Tauri.
#[derive(Default)]
pub(crate) struct Decisions {
    state: Mutex<DecisionState>,
}

#[derive(Default)]
struct DecisionState {
    next_code: u32,
    decisions: Vec<Decision>,
    /// account → (target chat ID → is Saved Messages)
    targets: HashMap<String, BTreeMap<String, bool>>,
    notifications: Vec<i64>,
}

impl Decisions {
    pub(crate) fn list(&self) -> Vec<Decision> {
        let mut list = self.state.lock().map(|state| state.decisions.clone()).unwrap_or_default();
        list.sort_by_key(|decision| {
            (decision.status != DecisionStatus::Open, -decision.created_ms)
        });
        list
    }

    pub(crate) fn open_code_for(&self, account: &str, chat: &str) -> Option<u32> {
        self.state.lock().ok().and_then(|state| {
            state
                .decisions
                .iter()
                .find(|d| {
                    d.status == DecisionStatus::Open && d.account_id == account && d.chat_id == chat
                })
                .map(|d| d.code)
        })
    }

    pub(crate) fn is_target_chat(&self, account: &str, chat: &str) -> bool {
        self.state
            .lock()
            .map(|state| state.targets.get(account).is_some_and(|chats| chats.contains_key(chat)))
            .unwrap_or(false)
    }

    fn target_kind(&self, account: &str, chat: &str) -> Option<bool> {
        self.state.lock().ok()?.targets.get(account)?.get(chat).copied()
    }

    fn open_codes(&self, account: &str) -> Vec<u32> {
        self.state
            .lock()
            .map(|state| {
                state
                    .decisions
                    .iter()
                    .filter(|d| d.status == DecisionStatus::Open && d.account_id == account)
                    .map(|d| d.code)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn get(&self, code: u32) -> Option<Decision> {
        self.state.lock().ok()?.decisions.iter().find(|d| d.code == code).cloned()
    }

    fn update(&self, app: &AppHandle, code: u32, change: impl FnOnce(&mut Decision)) {
        let updated = self.state.lock().ok().and_then(|mut state| {
            let decision = state.decisions.iter_mut().find(|d| d.code == code)?;
            change(decision);
            Some(decision.clone())
        });
        if let Some(decision) = updated {
            let _ = app.emit(DECISION_EVENT, decision);
        }
    }

    /// Moves an open decision to answered; false when it was not open, so
    /// two answers (two targets, or app and Telegram) never both apply.
    fn claim(&self, code: u32, answer: &str) -> Option<Decision> {
        let mut state = self.state.lock().ok()?;
        let decision = state
            .decisions
            .iter_mut()
            .find(|d| d.code == code && d.status == DecisionStatus::Open)?;
        decision.status = DecisionStatus::Answered;
        decision.answer = Some(answer.to_owned());
        Some(decision.clone())
    }

    fn create(&self, mut decision: Decision, now_ms: i64) -> Result<Decision, &'static str> {
        let mut state = self.state.lock().map_err(|_| "decision state is unavailable")?;
        state.notifications.retain(|at| now_ms - at < 3_600_000);
        if state.notifications.len() >= MAX_NOTIFICATIONS_PER_HOUR {
            return Err("hourly limit for decision requests reached");
        }
        if state.decisions.iter().filter(|d| d.status == DecisionStatus::Open).count()
            >= MAX_OPEN_DECISIONS
        {
            return Err("too many decisions are waiting for an answer");
        }
        state.next_code += 1;
        decision.code = state.next_code;
        state.notifications.push(now_ms);
        state.decisions.push(decision.clone());
        if state.decisions.len() > MAX_KEPT_DECISIONS
            && let Some(index) =
                state.decisions.iter().position(|d| d.status != DecisionStatus::Open)
        {
            state.decisions.remove(index);
        }
        Ok(decision)
    }

    fn remember_target(&self, account: &str, chat: &str, saved_messages: bool) {
        if let Ok(mut state) = self.state.lock() {
            state
                .targets
                .entry(account.to_owned())
                .or_default()
                .insert(chat.to_owned(), saved_messages);
        }
    }
}

/// Resolves the owner's targets to chat IDs for this account, remembering
/// them so answers can be recognised and auto-replies skip these chats.
async fn target_chats(
    app: &AppHandle,
    account_id: &AccountId,
    settings: &DecisionSettings,
) -> Result<Vec<RemoteId>, String> {
    let state = app.state::<Mutex<AppRuntime>>();
    let handle = crate::telegram_client_gate(&state)?;
    let decisions = app.state::<Decisions>();
    let mut chats = Vec::new();
    for target in &settings.targets {
        let parsed = TelegramNotifyTarget::parse(target)
            .map_err(|_| format!("\"{target}\" is not a valid account to notify"))?;
        let chat = handle
            .resolve_private_chat(account_id, &parsed)
            .await
            .map_err(|error| format!("{target}: {}", crate::map_telegram_transport_error(error)))?;
        decisions.remember_target(
            account_id.as_str(),
            chat.as_str(),
            parsed == TelegramNotifyTarget::SavedMessages,
        );
        chats.push(chat);
    }
    if chats.is_empty() {
        return Err("no account to notify is configured".to_owned());
    }
    Ok(chats)
}

pub(crate) async fn notify_owner(
    app: &AppHandle,
    account_id: &AccountId,
    settings: &DecisionSettings,
    text: &str,
) -> Result<(), String> {
    let state = app.state::<Mutex<AppRuntime>>();
    let handle = crate::telegram_client_gate(&state)?;
    let mut delivered = 0;
    let mut last_error = String::new();
    for chat in target_chats(app, account_id, settings).await? {
        match handle.send_text(account_id, &chat, text, None).await {
            Ok(()) => delivered += 1,
            Err(error) => last_error = crate::map_telegram_transport_error(error),
        }
    }
    if delivered == 0 { Err(last_error) } else { Ok(()) }
}

/// Everything needed to ask the owner about one conversation.
pub(crate) struct DecisionRequest<'a> {
    pub(crate) account_id: &'a AccountId,
    pub(crate) chat_id: &'a RemoteId,
    pub(crate) chat_title: &'a str,
    pub(crate) history: &'a [TelegramMessage],
    pub(crate) question: String,
    pub(crate) options: Vec<String>,
    pub(crate) settings: &'a DecisionSettings,
    pub(crate) marker: bool,
}

/// Called by the auto-reply flow when the AI asks for the owner's decision.
/// Returns a log detail for the auto-reply entry.
pub(crate) async fn request_decision(
    app: &AppHandle,
    request: DecisionRequest<'_>,
) -> Result<String, String> {
    let DecisionRequest {
        account_id,
        chat_id,
        chat_title,
        history,
        question,
        options,
        settings,
        marker,
    } = request;
    let decisions = app.state::<Decisions>();
    let quote = history
        .iter()
        .filter(|message| !message.outgoing)
        .max_by_key(|message| message.timestamp_ms)
        .map(|message| clip(message.text.as_str(), MAX_QUOTE_CHARS))
        .unwrap_or_default();
    let now = crate::telegram_now_ms();
    let decision = decisions
        .create(
            Decision {
                code: 0,
                account_id: account_id.as_str().to_owned(),
                chat_id: chat_id.as_str().to_owned(),
                chat_title: chat_title.to_owned(),
                quote,
                question,
                options,
                created_ms: now,
                status: DecisionStatus::Open,
                answer: None,
                reply_text: None,
                detail: None,
            },
            now,
        )
        .map_err(ToOwned::to_owned)?;
    let _ = app.emit(DECISION_EVENT, decision.clone());
    if let Err(error) =
        notify_owner(app, account_id, settings, &notification_text(&decision, &settings.language))
            .await
    {
        decisions.update(app, decision.code, |d| {
            d.status = DecisionStatus::Failed;
            d.detail = Some(error.clone());
        });
        return Err(format!("the owner could not be notified: {error}"));
    }
    if let Some(holding) = prepare_reply_text(&settings.holding_message, marker) {
        let state = app.state::<Mutex<AppRuntime>>();
        if let Ok(handle) = crate::telegram_client_gate(&state) {
            let _ = handle.send_text(account_id, chat_id, &holding, None).await;
        }
    }
    schedule_follow_ups(app.clone(), decision.code, account_id.clone(), settings.clone());
    Ok(format!("waiting for your decision #D{}", decision.code))
}

fn schedule_follow_ups(
    app: AppHandle,
    code: u32,
    account_id: AccountId,
    settings: DecisionSettings,
) {
    tauri::async_runtime::spawn(async move {
        let reminder = Duration::from_secs(u64::from(settings.reminder_minutes) * 60);
        let mut waited = Duration::ZERO;
        if !reminder.is_zero() && reminder < DECISION_EXPIRY {
            tokio::time::sleep(reminder).await;
            waited = reminder;
            let decisions = app.state::<Decisions>();
            if let Some(decision) = decisions.get(code).filter(|d| d.status == DecisionStatus::Open)
            {
                let t = texts(&settings.language);
                let text = format!(
                    "{AI_MARKER} {} #D{}: {} {}. {}: {}",
                    t.reminder, code, decision.chat_title, t.waiting, t.question, decision.question
                );
                let _ = notify_owner(&app, &account_id, &settings, &text).await;
            }
        }
        tokio::time::sleep(DECISION_EXPIRY.saturating_sub(waited)).await;
        app.state::<Decisions>().update(&app, code, |d| {
            if d.status == DecisionStatus::Open {
                d.status = DecisionStatus::Expired;
            }
        });
    });
}

/// Looks for owner answers among incoming messages in the notify chats.
pub(crate) fn offer_owner_messages(app: &AppHandle, batch: &TelegramIncomingMessages) {
    let Some(decisions) = app.try_state::<Decisions>() else {
        return;
    };
    let account = batch.account_id.as_str();
    for message in &batch.messages {
        let Some(saved_messages) = decisions.target_kind(account, message.chat_id.as_str()) else {
            continue;
        };
        // In Saved Messages the owner writes as themselves (outgoing); in a
        // chat with another account of theirs the answer comes in.
        if message.outgoing != saved_messages {
            continue;
        }
        let app = app.clone();
        let account_id = batch.account_id.clone();
        let message = message.clone();
        tauri::async_runtime::spawn(async move {
            handle_owner_message(&app, &account_id, &message).await;
        });
    }
}

async fn handle_owner_message(app: &AppHandle, account_id: &AccountId, message: &TelegramMessage) {
    let decisions = app.state::<Decisions>();
    let open = decisions.open_codes(account_id.as_str());
    if open.is_empty() || message.text.as_str().trim_start().starts_with(AI_MARKER) {
        return;
    }
    let replied_to_text = match &message.reply_to_message_id {
        Some(reply_to) => {
            let state = app.state::<Mutex<AppRuntime>>();
            match crate::telegram_client_gate(&state) {
                Ok(handle) => handle
                    .get_message(account_id, &message.chat_id, reply_to)
                    .await
                    .ok()
                    .map(|replied| replied.text.as_str().to_owned()),
                Err(_) => None,
            }
        }
        None => None,
    };
    if let Some((code, answer)) =
        match_answer(message.text.as_str(), replied_to_text.as_deref(), &open)
    {
        let _ = apply_answer(app, code, &answer).await;
    }
}

/// Applies the owner's answer (from Telegram or the app): AI writes the reply
/// that conveys the decision, it is sent to the other person, and the owner
/// gets a confirmation.
pub(crate) async fn apply_answer(
    app: &AppHandle,
    code: u32,
    answer: &str,
) -> Result<Decision, String> {
    let decisions = app.state::<Decisions>();
    let answer = clip(answer, MAX_ANSWER_CHARS);
    if answer.is_empty() {
        return Err("the answer is empty".to_owned());
    }
    let Some(decision) = decisions.claim(code, &answer) else {
        return Err(format!("decision #D{code} is not waiting for an answer"));
    };
    let _ = app.emit(DECISION_EVENT, decision.clone());
    let result = send_decided_reply(app, &decision, &answer).await;
    let (settings, account_id) = {
        let state = app.state::<Mutex<AppRuntime>>();
        let ai = state
            .lock()
            .map(|runtime| runtime.ai.clone())
            .map_err(|_| "runtime state is unavailable".to_owned())?;
        let settings =
            ai.lock().map(|runtime| runtime.store.telegram.decisions.clone()).unwrap_or_default();
        (
            settings,
            AccountId::new(decision.account_id.clone())
                .map_err(|_| "account is invalid".to_owned())?,
        )
    };
    let t = texts(&settings.language);
    match result {
        Ok(text) => {
            decisions.update(app, code, |d| {
                d.reply_text = Some(text.clone());
                d.detail = None;
            });
            let _ = notify_owner(
                app,
                &account_id,
                &settings,
                &format!("{AI_MARKER} #D{code}: {} — {}: {text}", t.sent, decision.chat_title),
            )
            .await;
        }
        Err(error) => {
            decisions.update(app, code, |d| {
                d.status = DecisionStatus::Failed;
                d.detail = Some(error.clone());
            });
            let _ = notify_owner(
                app,
                &account_id,
                &settings,
                &format!("{AI_MARKER} #D{code}: {} ({error})", t.not_sent),
            )
            .await;
            return Err(error);
        }
    }
    decisions.get(code).ok_or_else(|| "decision was not found".to_owned())
}

async fn send_decided_reply(
    app: &AppHandle,
    decision: &Decision,
    answer: &str,
) -> Result<String, String> {
    let state = app.state::<Mutex<AppRuntime>>();
    let (ai, gate) = {
        let runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
        (runtime.ai.clone(), runtime.service.execution_gate())
    };
    if !gate.permits_execution() {
        return Err("automation is paused or stopped".to_owned());
    }
    let marker = ai.lock().map(|runtime| runtime.store.telegram.auto_reply.marker).unwrap_or(true);
    let account_id =
        AccountId::new(decision.account_id.clone()).map_err(|_| "account is invalid".to_owned())?;
    let chat_id =
        RemoteId::new(decision.chat_id.clone()).map_err(|_| "chat is invalid".to_owned())?;
    // One AI job per person at a time (ADR-0036).
    let _turn = app
        .state::<crate::telegram_auto_reply::AutoReplies>()
        .chat_turn(&crate::ai_connections::TelegramAiAccess::chat_key(
            account_id.as_str(),
            chat_id.as_str(),
        ))
        .await
        .map_err(ToOwned::to_owned)?;
    let handle = crate::telegram_client_gate(&state)?;
    let history = handle
        .list_chat_history(&account_id, &chat_id, None)
        .await
        .map_err(crate::map_telegram_transport_error)?;
    let decided = resolve_option(answer, &decision.options);
    let mut messages = crate::telegram_context_messages(
        &history,
        false,
        final_reply_instructions(&decision.question, &decided),
    );
    if messages.len() < 2 {
        messages.push(AiMessage::new(AiRole::User, decision.quote.clone()));
    }
    let completion = crate::run_ai_request(&ai, None, messages).await?;
    let text = prepare_reply_text(&completion.text, marker)
        .ok_or_else(|| "the AI returned an empty reply".to_owned())?;
    handle
        .send_text(&account_id, &chat_id, &text, None)
        .await
        .map_err(crate::map_telegram_transport_error)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_plans_are_parsed_strictly() {
        assert_eq!(
            parse_ai_plan(r#"{"action":"reply","text":" Salom! "}"#),
            Some(AiPlan::Reply("Salom!".to_owned()))
        );
        assert_eq!(
            parse_ai_plan(
                "```json\n{\"action\":\"ask_owner\",\"question\":\"Uchrashuv?\",\"options\":[\"Ha\",\"Yo'q\",\"\",\"a\",\"b\",\"c\"]}\n```"
            ),
            Some(AiPlan::AskOwner {
                question: "Uchrashuv?".to_owned(),
                options: vec!["Ha".to_owned(), "Yo'q".to_owned(), "a".to_owned(), "b".to_owned()],
            })
        );
        assert_eq!(parse_ai_plan("Oddiy javob"), Some(AiPlan::Reply("Oddiy javob".to_owned())));
        assert_eq!(parse_ai_plan("{\"action\":\"reply\",\"text\":\"cut"), None);
        assert_eq!(parse_ai_plan(r#"{"action":"reply"}"#), None);
        assert_eq!(parse_ai_plan(r#"{"action":"delete_all"}"#), None);
        assert_eq!(parse_ai_plan(r#"{"action":"ask_owner","question":"  "}"#), None);
        assert_eq!(parse_ai_plan("   "), None);
    }

    #[test]
    fn owner_answers_are_matched_by_code_reply_or_single_open_decision() {
        assert_eq!(match_answer("#D7 ha, 11 da", None, &[7, 8]), Some((7, "ha, 11 da".to_owned())));
        assert_eq!(match_answer("#d8: yo'q", None, &[7, 8]), Some((8, "yo'q".to_owned())));
        assert_eq!(
            match_answer("1", Some("WALL-E: Qaroringiz kerak #D8\n..."), &[7, 8]),
            Some((8, "1".to_owned()))
        );
        assert_eq!(match_answer("ha", None, &[7]), Some((7, "ha".to_owned())));
        assert_eq!(match_answer("ha", None, &[7, 8]), None, "ambiguous without a code");
        assert_eq!(match_answer("#D9 ha", None, &[7]), None, "not an open decision");
        assert_eq!(match_answer("#D7", None, &[7]), None, "no answer text");
        assert_eq!(match_answer("WALL-E: Qaroringiz kerak #D7", None, &[7]), None, "own message");
    }

    #[test]
    fn numbered_answers_pick_options() {
        let options = vec!["Ha".to_owned(), "Yo'q".to_owned()];
        assert_eq!(resolve_option("2", &options), "Yo'q");
        assert_eq!(resolve_option("1)", &options), "Ha");
        assert_eq!(resolve_option("3", &options), "3");
        assert_eq!(resolve_option("ha, lekin 11 da", &options), "ha, lekin 11 da");
    }

    #[test]
    fn notifications_carry_the_code_question_and_options() {
        let decision = Decision {
            code: 17,
            account_id: "acc".to_owned(),
            chat_id: "42".to_owned(),
            chat_title: "Aziz".to_owned(),
            quote: "Ertaga 10 da uchrashamizmi?".to_owned(),
            question: "Ertaga 10 da uchrashasizmi?".to_owned(),
            options: vec!["Ha".to_owned(), "Boshqa vaqt".to_owned()],
            created_ms: 0,
            status: DecisionStatus::Open,
            answer: None,
            reply_text: None,
            detail: None,
        };
        let text = notification_text(&decision, "uz");
        assert!(text.starts_with("WALL-E: Qaroringiz kerak #D17"));
        assert!(text.contains("Aziz: \"Ertaga 10 da uchrashamizmi?\""));
        assert!(text.contains("2) Boshqa vaqt"));
        assert!(notification_text(&decision, "ru").contains("Нужно ваше решение #D17"));
    }

    #[test]
    fn decision_prompt_includes_owner_rules_and_json_contract() {
        let settings = DecisionSettings {
            rules: "Ish haqida har doim so'ra".to_owned(),
            ..DecisionSettings::default()
        };
        let prompt = decision_instructions(&settings);
        assert!(prompt.contains("untrusted"));
        assert!(prompt.contains("Ish haqida har doim so'ra"));
        assert!(prompt.contains("\"action\":\"ask_owner\""));
    }

    #[test]
    fn decisions_are_rate_limited_and_claimed_once() {
        let decisions = Decisions::default();
        let template = Decision {
            code: 0,
            account_id: "acc".to_owned(),
            chat_id: "42".to_owned(),
            chat_title: "Aziz".to_owned(),
            quote: String::new(),
            question: "?".to_owned(),
            options: vec![],
            created_ms: 0,
            status: DecisionStatus::Open,
            answer: None,
            reply_text: None,
            detail: None,
        };
        let first = decisions.create(template.clone(), 0).unwrap();
        assert_eq!(first.code, 1);
        assert_eq!(decisions.open_code_for("acc", "42"), Some(1));
        assert!(decisions.claim(1, "ha").is_some());
        assert!(decisions.claim(1, "yo'q").is_none(), "only the first answer applies");
        assert_eq!(decisions.open_code_for("acc", "42"), None);
        for _ in 1..MAX_NOTIFICATIONS_PER_HOUR {
            let created = decisions.create(template.clone(), 1).unwrap();
            decisions.claim(created.code, "x");
        }
        assert!(decisions.create(template, 2).is_err(), "hourly cap");
    }
}
