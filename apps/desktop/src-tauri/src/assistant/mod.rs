//! The task assistant (ADR-0038): an ordinary AI chat that can also fill in
//! task forms. Rust owns the drafts, searches Telegram for the names the
//! owner gives, decides what is missing, builds the final report and creates
//! tasks only on the owner's Create command. The conversation and drafts
//! live in memory only.

mod audit;
pub(crate) use audit::HistoryRow;
pub(crate) mod commands;
mod control;
pub(crate) mod draft;
mod files;
mod guide;
pub(crate) mod memory;
pub(crate) mod outgoing;
pub(crate) mod people;
mod plan;
mod when;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use time::{OffsetDateTime, PrimitiveDateTime};
use wall_e_adapter_telegram::TelegramNotifyTarget;
use wall_e_core::models::ChatKind;
use wall_e_core::{
    AccountId, RemoteId, ScheduledTask, ScheduledTaskState, TaskAction, TaskRepository,
    UtcTimestamp,
};

use crate::AppRuntime;
use draft::{
    Built, Candidate, Delivery, Draft, DraftKind, DraftPatch, LocalZone, Missing, NameRef,
    RefState, ScheduleDraft,
};
use files::Attachment;
use plan::{PlanKind, PromptInput, Speaker};

/// Visible conversation entries kept per session.
const MAX_ENTRIES: usize = 200;
const MAX_MESSAGE_CHARS: usize = 4_000;
/// Group titles and task names listed to the AI.
const MAX_LISTED: usize = 50;
/// Chats offered when the owner picks a person by hand.
const MAX_OPTIONS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EntryRole {
    Owner,
    Assistant,
    Notice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EntryKind {
    Text,
    Question,
    Explain,
    Error,
    Report,
    Created,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Entry {
    id: u64,
    role: EntryRole,
    kind: EntryKind,
    text: String,
    suggestions: Vec<String>,
    at_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ReportTask {
    draft: String,
    kind: DraftKind,
    name: String,
    delivery: Option<Delivery>,
    group: Option<String>,
    recipients: Vec<String>,
    /// The exact text, or empty when the AI writes it from `goal`.
    text: String,
    goal: String,
    schedule: ScheduleDraft,
    /// Local `YYYY-MM-DD HH:MM`.
    next_runs: Vec<String>,
    check_after_minutes: Option<u16>,
    reminders: Option<u8>,
    reminder_interval_minutes: Option<u16>,
    close_after_hours: Option<u8>,
    max_messages: Option<u8>,
    duration_hours: Option<u16>,
    nudge_hours: Option<u16>,
    messages_per_day: u32,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Report {
    id: String,
    tasks: Vec<ReportTask>,
    total_tasks: usize,
    messages_per_day: u32,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct DraftView {
    #[serde(flatten)]
    draft: Draft,
    missing: Vec<Missing>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct AssistantView {
    entries: Vec<Entry>,
    drafts: Vec<DraftView>,
    report: Option<Report>,
    ai_available: bool,
    telegram_ready: bool,
    busy: bool,
    zone: LocalZone,
    /// A command waiting for the owner's Yes or No (ADR-0039 point 3).
    confirm: Option<ConfirmView>,
    /// A confirmed language or theme change for the window to apply once.
    client_action: Option<control::ClientAction>,
    /// Chats picked with `@` in this conversation.
    picks: Vec<people::Pick>,
    /// A confirmed `/send` while it is held, being sent or failed.
    outgoing: Option<outgoing::OutgoingView>,
}

/// An inline confirmation, valid only for the command it was shown for and
/// only for [`CONFIRM_TTL_MS`].
#[derive(Debug, Clone, Serialize)]
pub(crate) struct ConfirmView {
    id: String,
    command: &'static str,
    /// From the registry or the change itself, never from the AI.
    risk: commands::Risk,
    text: String,
}

struct Confirm {
    view: ConfirmView,
    created_ms: i64,
    /// Exactly what Yes applies.
    action: control::Pending,
}

const CONFIRM_TTL_MS: i64 = 10 * 60 * 1_000;

/// What the window tells Rust about the owner on every call.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ClientInfo {
    zone: LocalZone,
    /// "uz", "ru" or "en": for the few messages Rust writes itself.
    language: String,
}

struct Session {
    entries: Vec<Entry>,
    turns: Vec<(Speaker, String)>,
    drafts: Vec<Draft>,
    next_draft: u32,
    report: Option<Report>,
    /// Free attachment text (untrusted) or a template summary for the AI.
    attachment: Option<String>,
    zone: LocalZone,
    language: String,
    confirm: Option<Confirm>,
    client_action: Option<control::ClientAction>,
    /// The AI's last note proposal, until Rust turns it into a confirmation.
    note_proposal: Option<plan::NoteProposal>,
    /// The AI's last message to send now, until Rust shows its confirmation.
    send_proposal: Option<plan::SendProposal>,
    /// What the last `@` search offered; a pick must be one of them.
    offered_picks: Vec<people::PickOption>,
    picks: Vec<people::Pick>,
    /// The last confirmed `/send`; kept when the conversation is cleared.
    outgoing: Option<outgoing::Outgoing>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            turns: Vec::new(),
            drafts: Vec::new(),
            next_draft: 0,
            report: None,
            attachment: None,
            zone: LocalZone { name: "Asia/Tashkent".to_owned(), offset_minutes: 300 },
            language: "uz".to_owned(),
            confirm: None,
            client_action: None,
            note_proposal: None,
            send_proposal: None,
            offered_picks: Vec::new(),
            picks: Vec::new(),
            outgoing: None,
        }
    }
}

/// Managed state. One session; the lock is never held across an AI call.
#[derive(Default)]
pub(crate) struct Assistant {
    session: Mutex<Session>,
    busy: AtomicBool,
    /// Bumped on Cancel/Create so a late AI reply is dropped.
    generation: AtomicU64,
    next_entry: AtomicU64,
}

struct BusyGuard<'a>(&'a AtomicBool);

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl Assistant {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Session>, String> {
        self.session.lock().map_err(|_| "the assistant is unavailable".to_owned())
    }

    fn begin(&self) -> Result<BusyGuard<'_>, String> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err("the assistant is still working on the last message".to_owned());
        }
        Ok(BusyGuard(&self.busy))
    }

    fn push(
        &self,
        session: &mut Session,
        role: EntryRole,
        kind: EntryKind,
        text: String,
        suggestions: Vec<String>,
    ) {
        let id = self.next_entry.fetch_add(1, Ordering::Relaxed);
        session.entries.push(Entry {
            id,
            role,
            kind,
            text,
            suggestions,
            at_ms: crate::telegram_now_ms(),
        });
        if session.entries.len() > MAX_ENTRIES {
            let extra = session.entries.len() - MAX_ENTRIES;
            session.entries.drain(..extra);
        }
    }
}

fn say(language: &str, key: &str) -> &'static str {
    match (language, key) {
        ("ru", "no_ai") => {
            "Нет подключения к AI. Добавьте его на странице «Модели AI». Шаблон Excel можно загрузить и без AI."
        }
        ("en", "no_ai") => {
            "There is no AI connection. Add one on the AI Models page. The Excel template works without AI."
        }
        (_, "no_ai") => {
            "AI ulanishi yo'q. Uni \"AI modellari\" sahifasida qo'shing. Excel shablonini AI'siz ham yuklash mumkin."
        }
        ("ru", "bad_reply") => "Не удалось понять ответ AI. Попробуйте ещё раз или скажите иначе.",
        ("en", "bad_reply") => {
            "The AI reply could not be understood. Try again or say it differently."
        }
        (_, "bad_reply") => {
            "AI javobini tushunib bo'lmadi. Qayta urinib ko'ring yoki boshqacha yozing."
        }
        ("ru", "report") => {
            "Всё готово. Проверьте отчёт и нажмите «Создать» (или напишите «создать»)."
        }
        ("en", "report") => {
            "Everything is ready. Check the report and press Create (or type \"create\")."
        }
        (_, "report") => {
            "Hammasi tayyor. Hisobotni tekshiring va \"Yaratish\"ni bosing (yoki \"yarat\" deb yozing)."
        }
        ("ru", "template") => {
            "Задачи из шаблона Excel подготовлены. Проверьте карточки выбора и недостающие поля справа."
        }
        ("en", "template") => {
            "Tasks from the Excel template are ready as drafts. Check the choice cards and missing fields on the right."
        }
        (_, "template") => {
            "Excel shablonidan vazifalar tayyorlandi. O'ngdagi tanlash kartalari va yetishmayotgan maydonlarni tekshiring."
        }
        ("ru", "created") => "Задачи созданы и включены. Их можно увидеть на странице «Задачи».",
        ("en", "created") => {
            "The tasks were created and enabled. You can see them on the Tasks page."
        }
        (_, "created") => {
            "Vazifalar yaratildi va yoqildi. Ularni \"Vazifalar\" sahifasida ko'rasiz."
        }
        ("ru", "secret") => {
            "Похоже, в сообщении ключ или токен. Оно не отправлено и не сохранено. Ключи вводятся только в защищённой форме (страница «Модели AI» или «Аккаунты»)."
        }
        ("en", "secret") => {
            "This message looks like it contains a key or token. It was not sent or kept. Keys are entered only in the protected form (AI Models or Accounts page)."
        }
        (_, "secret") => {
            "Xabarda kalit yoki token borga o'xshaydi. U yuborilmadi va saqlanmadi. Kalitlar faqat himoyalangan formada kiritiladi (\"AI modellari\" yoki \"Akkauntlar\" sahifasi)."
        }
        ("ru", "file") => "Файл прочитан",
        ("en", "file") => "File read",
        (_, "file") => "Fayl o'qildi",
        _ => "",
    }
}

fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

fn local_text(at: OffsetDateTime, zone: &LocalZone) -> String {
    let local = at.to_offset(zone.offset());
    format!("{} {:02}:{:02}", local.date(), local.hour(), local.minute())
}

fn handle(app: &AppHandle) -> Result<crate::TelegramAuthorizationHandle, String> {
    crate::telegram_client_gate(&app.state::<Mutex<AppRuntime>>())
}

fn ready_account(app: &AppHandle) -> Option<AccountId> {
    handle(app).ok().and_then(|handle| handle.ready_account())
}

fn ai_available(app: &AppHandle) -> bool {
    let state = app.state::<Mutex<AppRuntime>>();
    crate::ai_runtime(&state)
        .ok()
        .and_then(|ai| {
            ai.lock().ok().map(|runtime| runtime.store.connections.iter().any(|c| c.enabled))
        })
        .unwrap_or(false)
}

/// Missing items of every draft; builds the report when all are valid.
fn evaluate(session: &mut Session, account: Option<&AccountId>) -> Vec<Missing> {
    let now = now();
    let mut missing = Vec::new();
    let mut built = Vec::new();
    for draft in &session.drafts {
        match draft::build(draft, account, &session.zone, now) {
            Ok(task) => built.push((task, draft)),
            Err(items) => missing.extend(items),
        }
    }
    if !missing.is_empty() || built.is_empty() {
        session.report = None;
        return missing;
    }
    let tasks: Vec<ReportTask> =
        built.iter().map(|(task, draft)| report_task(task, draft, &session.zone)).collect();
    let fingerprint = serde_json::to_string(&session.drafts).unwrap_or_default();
    // Keep the same report (and its ID) while nothing changed.
    if session.report.as_ref().is_some_and(|report| report.id.ends_with(&short_hash(&fingerprint)))
    {
        return missing;
    }
    let mut bytes = [0_u8; 6];
    let random = getrandom::fill(&mut bytes).map(|()| hex::encode(bytes)).unwrap_or_default();
    session.report = Some(Report {
        id: format!("report-{random}-{}", short_hash(&fingerprint)),
        total_tasks: tasks.len(),
        messages_per_day: tasks.iter().map(|task| task.messages_per_day).sum(),
        tasks,
    });
    missing
}

fn short_hash(text: &str) -> String {
    // FNV-1a: only to notice changes, not for security.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn report_task(built: &Built, draft: &Draft, zone: &LocalZone) -> ReportTask {
    let mut task = ReportTask {
        draft: draft.id.clone(),
        kind: draft.kind.unwrap_or(DraftKind::Notification),
        name: built.name.clone(),
        delivery: None,
        group: None,
        recipients: Vec::new(),
        text: String::new(),
        goal: String::new(),
        schedule: draft.schedule.clone(),
        next_runs: draft::next_runs(built, 3).into_iter().map(|at| local_text(at, zone)).collect(),
        check_after_minutes: None,
        reminders: None,
        reminder_interval_minutes: None,
        close_after_hours: None,
        max_messages: None,
        duration_hours: None,
        nudge_hours: None,
        messages_per_day: draft::messages_per_day(built),
    };
    match &built.action {
        TaskAction::TelegramCheckIn {
            delivery,
            recipients,
            goal,
            message,
            check_after_minutes,
            reminders,
            reminder_interval_minutes,
            close_after_hours,
            ..
        } => {
            task.delivery = draft.delivery;
            if let wall_e_core::CheckInDelivery::Group { chat_title, .. } = delivery {
                task.group = Some(chat_title.clone());
            }
            task.recipients = recipients.iter().map(|r| r.name.clone()).collect();
            task.text.clone_from(message);
            task.goal.clone_from(goal);
            task.check_after_minutes = Some(*check_after_minutes);
            task.reminders = Some(*reminders);
            task.reminder_interval_minutes = Some(*reminder_interval_minutes);
            task.close_after_hours = Some(*close_after_hours);
        }
        TaskAction::TelegramMission {
            chat_title,
            goal,
            opening,
            max_messages,
            duration_hours,
            nudge_hours,
            ..
        } => {
            task.recipients = vec![chat_title.clone()];
            task.text.clone_from(opening);
            task.goal.clone_from(goal);
            task.max_messages = Some(*max_messages);
            task.duration_hours = Some(*duration_hours);
            task.nudge_hours = Some(*nudge_hours);
        }
        TaskAction::Notification { title, body } => {
            task.text = format!("{title}\n{body}");
        }
        _ => {}
    }
    task
}

fn view(app: &AppHandle, assistant: &Assistant, session: &mut Session) -> AssistantView {
    let account = ready_account(app);
    let missing = evaluate(session, account.as_ref());
    AssistantView {
        entries: session.entries.clone(),
        drafts: session
            .drafts
            .iter()
            .map(|draft| DraftView {
                draft: draft.clone(),
                missing: missing.iter().filter(|item| item.draft == draft.id).cloned().collect(),
            })
            .collect(),
        report: session.report.clone(),
        ai_available: ai_available(app),
        telegram_ready: account.is_some(),
        busy: assistant.busy.load(Ordering::SeqCst),
        zone: session.zone.clone(),
        confirm: session
            .confirm
            .as_ref()
            .filter(|confirm| crate::telegram_now_ms() - confirm.created_ms < CONFIRM_TTL_MS)
            .map(|confirm| confirm.view.clone()),
        client_action: session.client_action.take(),
        picks: session.picks.clone(),
        outgoing: session
            .outgoing
            .as_ref()
            .filter(|outgoing| {
                outgoing.is_active() || outgoing.state == outgoing::SendState::Failed
            })
            .map(outgoing::Outgoing::view),
    }
}

fn apply_client(session: &mut Session, client: &ClientInfo) {
    if !client.zone.name.trim().is_empty() && client.zone.name.len() <= 64 {
        session.zone = LocalZone {
            name: client.zone.name.trim().to_owned(),
            offset_minutes: client.zone.offset_minutes.clamp(-14 * 60, 14 * 60),
        };
    }
    if matches!(client.language.as_str(), "uz" | "ru" | "en") {
        session.language.clone_from(&client.language);
    }
}

// ---- Telegram search (Rust only; the AI never sees IDs) ----

async fn owner_id(app: &AppHandle, account: &AccountId) -> Option<i64> {
    handle(app).ok()?.account_info(account).await.ok()?.user_id.as_str().parse().ok()
}

async fn card(app: &AppHandle, account: &AccountId, id: i64, name: String) -> Candidate {
    let details = match (handle(app), RemoteId::new(id.to_string())) {
        (Ok(handle), Ok(chat)) => handle.contact_card(account, &chat).await.ok(),
        _ => None,
    };
    Candidate {
        id,
        name,
        username: details.as_ref().and_then(|card| card.username.clone()),
        last_message_ms: details.and_then(|card| card.last_message_ms),
    }
}

/// One-to-one chats with real people that match `query`.
async fn find_people(
    app: &AppHandle,
    account: &AccountId,
    query: &str,
) -> Result<Vec<Candidate>, String> {
    let handle = handle(app)?;
    let me = owner_id(app, account).await;
    if let Ok(TelegramNotifyTarget::Username(name)) = TelegramNotifyTarget::parse(query) {
        let chat =
            handle.resolve_private_chat(account, &TelegramNotifyTarget::Username(name)).await.ok();
        let Some(chat) = chat else { return Ok(Vec::new()) };
        let Ok(id) = chat.as_str().parse::<i64>() else { return Ok(Vec::new()) };
        if Some(id) == me
            || !handle.is_private_chat_with_person(account, &chat).await.unwrap_or(false)
        {
            return Ok(Vec::new());
        }
        let title = handle
            .get_chat(account, &chat)
            .await
            .map(|chat| chat.title.as_str().to_owned())
            .unwrap_or_else(|_| query.to_owned());
        return Ok(vec![card(app, account, id, title).await]);
    }
    let chats =
        handle.search_chats(account, query).await.map_err(crate::map_telegram_transport_error)?;
    let mut found = Vec::new();
    for chat in chats {
        if chat.kind != ChatKind::Direct || !draft::name_matches(query, chat.title.as_str()) {
            continue;
        }
        let Ok(id) = chat.remote_chat_id.as_str().parse::<i64>() else { continue };
        if id <= 0 || Some(id) == me || found.iter().any(|known: &Candidate| known.id == id) {
            continue;
        }
        if !handle.is_private_chat_with_person(account, &chat.remote_chat_id).await.unwrap_or(false)
        {
            continue;
        }
        found.push(card(app, account, id, chat.title.as_str().to_owned()).await);
        if found.len() > 8 {
            break;
        }
    }
    Ok(found)
}

/// Groups the owner administers whose title matches `query`.
async fn find_groups(
    app: &AppHandle,
    account: &AccountId,
    query: Option<&str>,
) -> Result<Vec<Candidate>, String> {
    let handle = handle(app)?;
    let chats = match query {
        Some(query) => handle.search_chats(account, query).await,
        None => handle.list_chats(account).await,
    }
    .map_err(crate::map_telegram_transport_error)?;
    let mut found = Vec::new();
    for chat in chats {
        if chat.kind != ChatKind::Group
            || query.is_some_and(|query| !draft::name_matches(query, chat.title.as_str()))
        {
            continue;
        }
        let Ok(id) = chat.remote_chat_id.as_str().parse::<i64>() else { continue };
        if crate::telegram_check_ins::ensure_group_admin(app, account, &chat.remote_chat_id)
            .await
            .is_err()
        {
            continue;
        }
        found.push(card(app, account, id, chat.title.as_str().to_owned()).await);
        if found.len() >= MAX_OPTIONS {
            break;
        }
    }
    Ok(found)
}

async fn group_members(
    app: &AppHandle,
    account: &AccountId,
    group: i64,
) -> Result<Vec<Candidate>, String> {
    Ok(members_with_roles(app, account, group)
        .await?
        .into_iter()
        .map(|(member, _)| member)
        .collect())
}

/// Group members other than the owner and bots, each with whether they
/// are the group's owner or an administrator.
async fn members_with_roles(
    app: &AppHandle,
    account: &AccountId,
    group: i64,
) -> Result<Vec<(Candidate, bool)>, String> {
    let members =
        crate::telegram_check_ins::group_members(app, account.as_str(), &group.to_string()).await?;
    Ok(members
        .into_iter()
        .filter(|member| !member.is_bot)
        .map(|member| {
            let candidate = Candidate {
                id: member.user_id,
                name: member.name,
                username: None,
                last_message_ms: None,
            };
            (candidate, member.is_admin)
        })
        .collect())
}

/// Everyone of the group except the owner, administrators and bots.
fn everyone_refs(members: &[(Candidate, bool)]) -> Vec<NameRef> {
    members
        .iter()
        .filter(|(_, is_admin)| !is_admin)
        .map(|(member, _)| NameRef {
            query: member.name.clone(),
            state: RefState::Resolved { id: member.id, name: member.name.clone() },
        })
        .collect()
}

/// Searches every pending name of the drafts. Errors become "not found"
/// so one failing search never blocks the others.
/// A search result as a resolution, with the last choice for that name first.
fn resolve_found(known: &people::Known, query: &str, mut found: Vec<Candidate>) -> RefState {
    memory::prefer(&mut found, known.last(query));
    draft::resolution(found)
}

async fn resolve_pending(
    app: &AppHandle,
    mut drafts: Vec<Draft>,
    known: &people::Known,
) -> Vec<Draft> {
    let Some(account) = ready_account(app) else { return drafts };
    for draft in &mut drafts {
        if !draft.has_pending() {
            continue;
        }
        let telegram = matches!(draft.kind, Some(DraftKind::CheckIn | DraftKind::Conversation));
        if !telegram {
            continue;
        }
        let in_group =
            draft.kind == Some(DraftKind::CheckIn) && draft.delivery == Some(Delivery::Group);
        if in_group {
            if let Some(group) =
                draft.group.as_mut().filter(|group| group.state == RefState::Pending)
            {
                group.state = match known.group(&group.query) {
                    Some((id, name)) => RefState::Resolved { id, name },
                    None => resolve_found(
                        known,
                        &group.query,
                        find_groups(app, &account, Some(&group.query)).await.unwrap_or_default(),
                    ),
                };
            }
            let Some(group_id) = draft.group.as_ref().and_then(NameRef::resolved).map(|(id, _)| id)
            else {
                continue;
            };
            let Ok(with_roles) = members_with_roles(app, &account, group_id).await else {
                continue;
            };
            if draft.wants_members() {
                draft.people = everyone_refs(&with_roles);
                draft.everyone_loaded = true;
            }
            let members: Vec<Candidate> =
                with_roles.into_iter().map(|(member, _)| member).collect();
            for person in draft.people.iter_mut().filter(|person| person.state == RefState::Pending)
            {
                if let Some((id, name)) = known
                    .person(&person.query)
                    .filter(|(id, _)| members.iter().any(|member| member.id == *id))
                {
                    person.state = RefState::Resolved { id, name };
                    continue;
                }
                let query = person.query.trim_start_matches('@').to_owned();
                let found: Vec<Candidate> = members
                    .iter()
                    .filter(|member| draft::name_matches(&query, &member.name))
                    .cloned()
                    .collect();
                person.state = resolve_found(known, &person.query, found);
            }
        } else if draft.delivery.is_some() || draft.kind == Some(DraftKind::Conversation) {
            for person in draft.people.iter_mut().filter(|person| person.state == RefState::Pending)
            {
                person.state = match known.person(&person.query) {
                    Some((id, name)) => RefState::Resolved { id, name },
                    None => resolve_found(
                        known,
                        &person.query,
                        find_people(app, &account, &person.query).await.unwrap_or_default(),
                    ),
                };
            }
        }
    }
    drafts
}

/// Merges searched names back into the session, unless the owner changed
/// that name meanwhile.
fn merge_resolutions(session: &mut Session, resolved: Vec<Draft>) {
    for fresh in resolved {
        let Some(current) = session.drafts.iter_mut().find(|draft| draft.id == fresh.id) else {
            continue;
        };
        if current.kind != fresh.kind || current.delivery != fresh.delivery {
            continue;
        }
        if let (Some(group), Some(found)) = (current.group.as_mut(), fresh.group.clone())
            && group.state == RefState::Pending
            && group.query == found.query
        {
            group.state = found.state;
        }
        let same_group = current.group.as_ref().and_then(NameRef::resolved).map(|(id, _)| id)
            == fresh.group.as_ref().and_then(NameRef::resolved).map(|(id, _)| id);
        if current.wants_members() && fresh.everyone_loaded && same_group {
            current.people = fresh.people;
            current.everyone_loaded = true;
            continue;
        }
        for found in fresh.people {
            if let Some(person) = current
                .people
                .iter_mut()
                .find(|person| person.state == RefState::Pending && person.query == found.query)
            {
                person.state = found.state;
            }
        }
    }
}

async fn resolve_session(app: &AppHandle, assistant: &Assistant) -> Result<(), String> {
    let drafts = assistant.lock()?.drafts.clone();
    if !drafts.iter().any(Draft::has_pending) {
        return Ok(());
    }
    let known = people::known(app);
    let resolved = resolve_pending(app, drafts, &known).await;
    merge_resolutions(&mut *assistant.lock()?, resolved);
    Ok(())
}

// ---- The AI loop ----

async fn context_lists(app: &AppHandle) -> (Vec<String>, Vec<String>) {
    let mut groups = Vec::new();
    if let Some(account) = ready_account(app)
        && let Ok(handle) = handle(app)
        && let Ok(chats) = handle.list_chats(&account).await
    {
        groups = chats
            .into_iter()
            .filter(|chat| chat.kind == ChatKind::Group)
            .map(|chat| chat.title.as_str().to_owned())
            .take(MAX_LISTED)
            .collect();
    }
    let state = app.state::<Mutex<AppRuntime>>();
    let tasks = match crate::task_repository(&state) {
        Ok(repository) => {
            use wall_e_core::TaskRepository;
            repository
                .list_tasks()
                .await
                .map(|tasks| tasks.into_iter().map(|task| task.name).take(MAX_LISTED).collect())
                .unwrap_or_default()
        }
        Err(_) => Vec::new(),
    };
    (groups, tasks)
}

/// One AI step: call, parse (one retry on a malformed reply), apply patches.
/// Returns the plan kind, or `None` when the reply was dropped.
async fn ai_step(
    app: &AppHandle,
    assistant: &Assistant,
    generation: u64,
    follow_up: Option<&str>,
) -> Result<Option<PlanKind>, String> {
    let state = app.state::<Mutex<AppRuntime>>();
    let ai = crate::ai_runtime(&state)?;
    let (groups, tasks) = context_lists(app).await;
    let account = ready_account(app);
    let (mut messages, language) = {
        let mut session = assistant.lock()?;
        let missing = evaluate(&mut session, account.as_ref());
        let local = now().to_offset(session.zone.offset());
        let latest = session
            .turns
            .iter()
            .rev()
            .find(|(speaker, _)| *speaker == Speaker::Owner)
            .map(|(_, text)| text.clone())
            .unwrap_or_default();
        let time_hint =
            when::parse_when(&latest, PrimitiveDateTime::new(local.date(), local.time()))
                .map(|reading| when::hint(&reading));
        // Guide sections for the question (ADR-0043); the task-form rules
        // only when the message may be about tasks.
        let topics = guide::select(&latest);
        let task_rules = !session.drafts.is_empty()
            || time_hint.is_some()
            || follow_up.is_some()
            || session.attachment.is_some()
            || topics.is_empty()
            || topics.iter().any(|topic| topic.task);
        let guide_text = guide::text_for(&session.language, &topics);
        let today = format!("{} {}", local.date(), local.weekday());
        let zone = format!(
            "{} (UTC{:+})",
            session.zone.name,
            f64::from(session.zone.offset_minutes) / 60.0
        );
        (
            plan::prompt(&PromptInput {
                turns: &session.turns,
                drafts: &session.drafts,
                missing: &missing,
                today: &today,
                zone: &zone,
                groups: &groups,
                tasks: &tasks,
                attachment: session.attachment.as_deref(),
                follow_up,
                time_hint,
                guide: guide_text.as_deref(),
                task_rules,
            }),
            session.language.clone(),
        )
    };
    let mut attempt = 0;
    let parsed = loop {
        let reply =
            crate::run_ai_request(&ai, None, messages.clone()).await.map_err(String::from)?;
        let result = plan::parse_plan(&reply.text).and_then(|plan| {
            // Patches are checked on a copy first: a plan applies whole or not at all.
            let session = assistant.lock()?;
            let mut drafts = session.drafts.clone();
            let mut next = session.next_draft;
            drop(session);
            for patch in &plan.patches {
                draft::apply_patch(&mut drafts, patch, &mut next)?;
            }
            Ok((plan, drafts, next))
        });
        match result {
            Ok(done) => break Some(done),
            Err(error) if attempt == 0 => {
                attempt += 1;
                messages.push(wall_e_adapter_ai::AiMessage::new(
                    wall_e_adapter_ai::AiRole::Assistant,
                    reply.text,
                ));
                messages.push(wall_e_adapter_ai::AiMessage::new(
                    wall_e_adapter_ai::AiRole::User,
                    plan::retry_note(&error),
                ));
            }
            Err(_) => break None,
        }
    };
    let mut session = assistant.lock()?;
    if assistant.generation.load(Ordering::SeqCst) != generation {
        return Ok(None);
    }
    let Some((plan, drafts, next)) = parsed else {
        let text = say(&language, "bad_reply").to_owned();
        assistant.push(&mut session, EntryRole::Notice, EntryKind::Error, text, Vec::new());
        return Ok(None);
    };
    if !plan.patches.is_empty() {
        // Edits made by the owner while the AI was thinking stay: patches
        // were built on the drafts as they were, so apply them again on the
        // current drafts.
        let mut current = session.drafts.clone();
        let mut counter = session.next_draft;
        let mut ok = true;
        for patch in &plan.patches {
            if draft::apply_patch(&mut current, patch, &mut counter).is_err() {
                ok = false;
                break;
            }
        }
        if ok {
            session.drafts = current;
            session.next_draft = counter;
        } else {
            session.drafts = drafts;
            session.next_draft = next;
        }
    }
    let kind = match plan.kind {
        PlanKind::Ask => EntryKind::Question,
        PlanKind::Explain => EntryKind::Explain,
        _ => EntryKind::Text,
    };
    session.note_proposal = plan.note.clone();
    session.send_proposal = plan.send.clone();
    session.turns.push((Speaker::Assistant, plan.message.clone()));
    assistant.push(&mut session, EntryRole::Assistant, kind, plan.message, plan.suggestions);
    Ok(Some(plan.kind))
}

/// After a change: search names, then either show the report or (when the
/// AI did not ask) let it turn the first missing item into a question.
async fn settle(
    app: &AppHandle,
    assistant: &Assistant,
    generation: u64,
    kind: Option<PlanKind>,
) -> Result<(), String> {
    resolve_session(app, assistant).await?;
    let account = ready_account(app);
    let needs_question = {
        let mut session = assistant.lock()?;
        let missing = evaluate(&mut session, account.as_ref());
        if session.report.is_some() {
            let text = say(&session.language, "report").to_owned();
            if session.entries.last().is_none_or(|entry| entry.kind != EntryKind::Report) {
                assistant.push(
                    &mut session,
                    EntryRole::Notice,
                    EntryKind::Report,
                    text,
                    Vec::new(),
                );
            }
            false
        } else {
            let open: Vec<&Missing> = missing.iter().filter(|item| !item.choice).collect();
            !open.is_empty() && matches!(kind, Some(PlanKind::Patch | PlanKind::Ready))
        }
    };
    if needs_question && ai_available(app) {
        ai_step(app, assistant, generation, Some("Some fields are still missing (see \"missing\"). Ask the owner about the first one."))
            .await?;
        resolve_session(app, assistant).await?;
    }
    Ok(())
}

fn is_create_command(text: &str) -> bool {
    matches!(
        text.trim().trim_end_matches(['.', '!']).to_lowercase().as_str(),
        "yarat" | "yaratish" | "create" | "создать" | "создай"
    )
}

// ---- Chat commands (ADR-0039) ----
//
// Commands are handled in Rust before any AI call. Their messages and
// results stay out of `turns`, so the AI does not see them.

fn tr(language: &str, uz: &str, ru: &str, en: &str) -> String {
    match language {
        "ru" => ru,
        "en" => en,
        _ => uz,
    }
    .to_owned()
}

fn ms_text(ms: i64, zone: &LocalZone) -> String {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)
        .map(|at| local_text(at, zone))
        .unwrap_or_default()
}

fn local_date(ms: i64, zone: &LocalZone) -> Option<time::Date> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)
        .ok()
        .map(|at| at.to_offset(zone.offset()).date())
}

/// Shows the owner's command and one answer written by Rust.
fn command_reply(
    app: &AppHandle,
    assistant: &Assistant,
    client: &ClientInfo,
    shown: &str,
    answer: impl FnOnce(&str) -> (EntryKind, String),
) -> Result<AssistantView, String> {
    let mut session = assistant.lock()?;
    apply_client(&mut session, client);
    assistant.push(&mut session, EntryRole::Owner, EntryKind::Text, shown.to_owned(), Vec::new());
    let (kind, text) = answer(&session.language);
    assistant.push(&mut session, EntryRole::Assistant, kind, text, Vec::new());
    Ok(view(app, assistant, &mut session))
}

fn unknown_command_text(language: &str, near: &[String]) -> String {
    let mut text =
        tr(language, "Bunday buyruq yo'q.", "Такой команды нет.", "There is no such command.");
    if !near.is_empty() {
        text.push(' ');
        text.push_str(&tr(language, "Balki: ", "Может быть: ", "Did you mean: "));
        text.push_str(&near.join(", "));
        text.push('?');
    }
    text.push(' ');
    text.push_str(&tr(
        language,
        "Hammasini ko'rish uchun /help yozing.",
        "Напишите /help, чтобы увидеть все.",
        "Type /help to see them all.",
    ));
    text
}

fn page_only_text(language: &str, name: &str) -> String {
    if commands::find(name).is_some_and(|spec| spec.risk == commands::Risk::Secret) {
        return tr(
            language,
            "Akkauntga kirish va kalitlar faqat himoyalangan formada: \"Akkauntlar\" sahifasini oching. Kod, parol va kalitlarni chatga yozmang.",
            "Вход в аккаунт и ключи — только в защищённой форме: откройте страницу «Аккаунты». Не пишите коды, пароли и ключи в чат.",
            "Signing in and keys use the protected form only: open the Accounts page. Do not type codes, passwords or keys in the chat.",
        );
    }
    tr(
        language,
        "Bu buyruq chatda keyingi bosqichda ishlaydi. Hozircha chapdagi menyudan tegishli sahifani oching.",
        "Эта команда заработает в чате на следующем этапе. Пока откройте нужную страницу в меню слева.",
        "This command will work from the chat in a later step. For now open its page from the menu on the left.",
    )
}

fn form_prompt_text(language: &str, name: &str) -> String {
    if name == "mission" {
        return tr(
            language,
            "Kim bilan va nima haqida gaplashish kerak? Masalan: /suhbat Aziz bilan sayt dizayni qachon tayyor bo'lishini aniqla",
            "С кем и о чём поговорить? Например: /беседа узнай у Азиза, когда будет готов дизайн сайта",
            "Who should I talk to, and about what? For example: /mission ask Aziz when the website design will be ready",
        );
    }
    tr(
        language,
        "Vazifani yozing: kimga, nima va qachon. Masalan: /vazifa har kuni 9:00 da savdo guruhiga hisobot yuborishni eslat",
        "Опишите задачу: кому, что и когда. Например: /задача каждый день в 9:00 напоминай группе продаж прислать отчёт",
        "Describe the task: who, what and when. For example: /task every day at 9:00 remind the sales group to send their report",
    )
}

/// `/help <topic or question>`: the matching guide sections, shown as they
/// are, without AI (ADR-0043).
fn help_topic_text(language: &str, query: &str) -> String {
    let topics = guide::select(query);
    if let Some(text) = guide::text_for(language, &topics) {
        return text;
    }
    let mut text = tr(
        language,
        "Bu bo'yicha qo'llanma topilmadi. Mavzular:",
        "По этому запросу в руководстве ничего нет. Темы:",
        "The guide has nothing on that. Topics:",
    );
    for (id, title) in guide::titles(language) {
        text.push_str("\n/help ");
        text.push_str(id);
        text.push_str(" — ");
        text.push_str(title);
    }
    text
}

fn help_text(language: &str) -> String {
    let mut text = tr(
        language,
        "Buyruqlar (xabar boshida yoziladi):",
        "Команды (пишутся в начале сообщения):",
        "Commands (type them at the start of a message):",
    );
    for info in commands::list(language) {
        text.push_str("\n/");
        text.push_str(info.name);
        if let Some(alias) = info.alias {
            text.push_str(" (/");
            text.push_str(alias);
            text.push(')');
        }
        text.push_str(" — ");
        text.push_str(info.description);
        if info.readiness == commands::Readiness::Page {
            text.push_str(&tr(language, " · sahifada", " · на странице", " · on its page"));
        }
    }
    text.push_str("\n\n");
    text.push_str(&tr(
        language,
        "Qo'llanma: /yordam <mavzu yoki savol>, masalan /yordam telegram.",
        "Руководство: /помощь <тема или вопрос>, например /помощь telegram.",
        "Guide: /help <topic or question>, for example /help telegram.",
    ));
    text.push('\n');
    text.push_str(&tr(
        language,
        "Buyruqsiz ham oddiy so'z bilan yozishingiz mumkin.",
        "Можно писать и без команды, своими словами.",
        "You can also write without a command, in your own words.",
    ));
    text
}

fn automation_text(language: &str, status: &wall_e_core::RuntimeStatus) -> String {
    if status.emergency_stop {
        tr(language, "favqulodda to'xtatilgan", "аварийная остановка", "emergency stop")
    } else if status.automation_paused {
        tr(language, "pauzada", "на паузе", "paused")
    } else {
        tr(language, "ishlayapti", "работает", "running")
    }
}

fn runtime_status(app: &AppHandle) -> wall_e_core::RuntimeStatus {
    crate::get_runtime_status(app.state::<Mutex<AppRuntime>>())
}

async fn status_text(app: &AppHandle, language: &str, zone: &LocalZone) -> String {
    let status = runtime_status(app);
    let mut lines = vec![format!(
        "{}: {}",
        tr(language, "Avtomatlashtirish", "Автоматизация", "Automation"),
        automation_text(language, &status)
    )];
    let now_ms = crate::telegram_now_ms();
    let connections: Vec<String> = crate::ai_runtime(&app.state::<Mutex<AppRuntime>>())
        .ok()
        .and_then(|ai| {
            let runtime = ai.lock().ok()?;
            let usage = runtime.pool_usage();
            Some(
                runtime
                    .store
                    .connections
                    .iter()
                    .filter(|connection| connection.enabled)
                    .map(|connection| {
                        let load = usage.iter().find(|item| item.id == connection.id);
                        let mut line = format!(
                            "  • {}: {}/{}",
                            connection.label,
                            load.map_or(0, |item| item.busy),
                            connection.max_concurrent
                        );
                        if let Some(item) = load {
                            if item.cooldown_until_owner {
                                line.push_str(&tr(
                                    language,
                                    " · to'xtatilgan",
                                    " · остановлено",
                                    " · stopped",
                                ));
                            } else if let Some(until) =
                                item.cooldown_until_ms.filter(|until| *until > now_ms)
                            {
                                line.push_str(&format!(
                                    " · {} {}",
                                    tr(language, "kutish", "пауза до", "cooling down until"),
                                    ms_text(until, zone)
                                ));
                            }
                        }
                        line
                    })
                    .collect(),
            )
        })
        .unwrap_or_default();
    lines.push(format!(
        "{}: {}",
        tr(
            language,
            "AI ulanishlari (band/sig'im)",
            "Подключения AI (занято/ёмкость)",
            "AI connections (busy/capacity)"
        ),
        if connections.is_empty() { tr(language, "yo'q", "нет", "none") } else { String::new() }
    ));
    lines.extend(connections);
    if let Ok(repository) = crate::task_repository(&app.state::<Mutex<AppRuntime>>())
        && let Ok(tasks) = repository.list_tasks().await
    {
        let enabled = tasks.iter().filter(|task| task.state == ScheduledTaskState::Enabled).count();
        lines.push(format!(
            "{}: {enabled} / {}",
            tr(language, "Yoqilgan vazifalar", "Включённые задачи", "Enabled tasks"),
            tasks.len()
        ));
    }
    match crate::telegram_check_ins::list(app).await {
        Ok(rounds) => {
            let open: Vec<_> = rounds
                .iter()
                .filter(|round| round.status == crate::telegram_check_ins::RoundStatus::Open)
                .collect();
            lines.push(format!(
                "{}: {}",
                tr(language, "Ochiq tekshiruvlar", "Открытые проверки", "Open check-ins"),
                open.len()
            ));
            let today = local_date(now_ms, zone);
            let silent: Vec<String> = open
                .iter()
                .filter(|round| local_date(round.started_ms, zone) == today)
                .flat_map(|round| {
                    round
                        .recipients
                        .iter()
                        .filter(|person| person.answered_ms.is_none() && person.error.is_none())
                        .map(move |person| format!("{} ({})", person.name, round.task_name))
                })
                .take(30)
                .collect();
            if !silent.is_empty() {
                lines.push(format!(
                    "{}: {}",
                    tr(
                        language,
                        "Bugun javob bermaganlar",
                        "Сегодня не ответили",
                        "Not answered today"
                    ),
                    silent.join(", ")
                ));
            }
        }
        Err(_) => lines.push(tr(
            language,
            "Tekshiruvlar hozir mavjud emas.",
            "Проверки сейчас недоступны.",
            "Check-ins are not available right now.",
        )),
    }
    if let Ok(missions) = crate::telegram_missions::list(app).await {
        use crate::telegram_missions::MissionStatus;
        let active =
            missions.iter().filter(|mission| mission.status == MissionStatus::Active).count();
        let paused =
            missions.iter().filter(|mission| mission.status == MissionStatus::Paused).count();
        lines.push(format!(
            "{}: {active} · {}: {paused}",
            tr(language, "Faol suhbatlar", "Активные беседы", "Active conversations"),
            tr(language, "javob kutayotgan", "ждут вас", "waiting for you")
        ));
    }
    lines.join("\n")
}

fn task_state_text(language: &str, state: ScheduledTaskState) -> String {
    match state {
        ScheduledTaskState::Enabled => tr(language, "yoqilgan", "включена", "enabled"),
        ScheduledTaskState::Disabled => tr(language, "o'chirilgan", "выключена", "disabled"),
        ScheduledTaskState::Cancelled => tr(language, "bekor qilingan", "отменена", "cancelled"),
    }
}

async fn tasks_text(app: &AppHandle, language: &str, zone: &LocalZone) -> String {
    let tasks = match crate::task_repository(&app.state::<Mutex<AppRuntime>>()) {
        Ok(repository) => repository.list_tasks().await.map_err(|_| ()),
        Err(_) => Err(()),
    };
    let Ok(mut tasks) = tasks else {
        return tr(
            language,
            "Vazifalar ombori hozir tayyor emas.",
            "Хранилище задач сейчас не готово.",
            "Task storage is not ready right now.",
        );
    };
    if tasks.is_empty() {
        return tr(
            language,
            "Hali vazifa yo'q. Yaratish uchun /vazifa yozing.",
            "Задач пока нет. Чтобы создать, напишите /задача.",
            "There are no tasks yet. Type /task to create one.",
        );
    }
    control::sort_tasks(&mut tasks);
    let mut text = format!("{} ({}):", tr(language, "Vazifalar", "Задачи", "Tasks"), tasks.len());
    for (number, task) in tasks.iter().take(30).enumerate() {
        text.push_str(&format!(
            "\n{}. {} — {}",
            number + 1,
            task.name,
            task_state_text(language, task.state)
        ));
        let next = task.next_due_at.as_ref().and_then(|at| {
            OffsetDateTime::parse(at.as_str(), &time::format_description::well_known::Rfc3339).ok()
        });
        if let (ScheduledTaskState::Enabled, Some(next)) = (task.state, next) {
            text.push_str(&format!(
                " · {} {}",
                tr(language, "keyingisi", "следующий", "next"),
                local_text(next, zone)
            ));
        }
    }
    if tasks.len() > 30 {
        text.push_str(&format!("\n… +{}", tasks.len() - 30));
    }
    text.push_str("\n\n");
    text.push_str(&tr(
        language,
        "Raqam yoki nom bilan: /vazifalar yoq | o'chir | ishga | yo'qot <raqam>. Tahrirlash \"Vazifalar\" sahifasida.",
        "По номеру или имени: /задачи вкл | выкл | запустить | удалить <номер>. Изменять — на странице «Задачи».",
        "By number or name: /tasks on | off | run | delete <number>. Edit on the Tasks page.",
    ));
    text
}

fn mission_status_text(language: &str, status: crate::telegram_missions::MissionStatus) -> String {
    use crate::telegram_missions::MissionStatus as S;
    match status {
        S::Active => tr(language, "faol", "активна", "active"),
        S::Paused => tr(language, "sizni kutyapti", "ждёт вас", "waiting for you"),
        S::Done => tr(language, "bajarildi", "выполнена", "done"),
        S::Expired => tr(language, "muddati tugadi", "истекла", "expired"),
        S::LimitReached => tr(language, "limitga yetdi", "лимит исчерпан", "limit reached"),
        S::Stopped => tr(language, "to'xtatildi", "остановлена", "stopped"),
        S::Failed => tr(language, "xato", "ошибка", "failed"),
    }
}

async fn report_text(app: &AppHandle, language: &str, zone: &LocalZone) -> String {
    use crate::telegram_check_ins::RoundStatus;
    let mut text = String::new();
    if let Ok(mut rounds) = crate::telegram_check_ins::list(app).await {
        rounds.sort_by_key(|round| std::cmp::Reverse(round.started_ms));
        text.push_str(&tr(language, "Tekshiruvlar:", "Проверки:", "Check-ins:"));
        if rounds.is_empty() {
            text.push_str(&format!(" {}", tr(language, "yo'q", "нет", "none")));
        }
        for round in rounds.iter().take(10) {
            let total = round.recipients.len();
            let answered =
                round.recipients.iter().filter(|person| person.answered_ms.is_some()).count();
            let status = match round.status {
                RoundStatus::Open => tr(language, "ochiq", "открыта", "open"),
                RoundStatus::Closed => tr(language, "yopilgan", "закрыта", "closed"),
                RoundStatus::Failed => tr(language, "xato", "ошибка", "failed"),
            };
            text.push_str(&format!(
                "\n• {} — {} — {answered}/{total} {} — {status}",
                round.task_name,
                ms_text(round.started_ms, zone),
                tr(language, "javob", "ответили", "answered")
            ));
        }
    }
    if let Ok(mut missions) = crate::telegram_missions::list(app).await {
        missions.sort_by_key(|mission| std::cmp::Reverse(mission.started_ms));
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&tr(language, "Suhbatlar:", "Беседы:", "Conversations:"));
        if missions.is_empty() {
            text.push_str(&format!(" {}", tr(language, "yo'q", "нет", "none")));
        }
        for mission in missions.iter().take(10) {
            text.push_str(&format!(
                "\n• {} — {} — {}/{} {}",
                mission.chat_title,
                mission_status_text(language, mission.status),
                mission.messages_sent,
                mission.max_messages,
                tr(language, "xabar", "сообщ.", "messages")
            ));
        }
    }
    if text.is_empty() {
        return tr(
            language,
            "Natijalar hozir mavjud emas.",
            "Результаты сейчас недоступны.",
            "Results are not available right now.",
        );
    }
    text.push_str("\n\n");
    text.push_str(&tr(
        language,
        "Batafsil: \"Vazifalar\" sahifasidagi natijalar bo'limi.",
        "Подробно: раздел результатов на странице «Задачи».",
        "Details: the results tab on the Tasks page.",
    ));
    text
}

/// Runs a command of readiness `Now`. `/pause` and `/stop` act at once,
/// without the AI pool and even while the assistant is busy: both only make
/// WALL-E send less. `/resume` asks first.
async fn run_command(
    app: &AppHandle,
    assistant: &Assistant,
    client: &ClientInfo,
    name: &'static str,
    rest: &str,
    shown: &str,
) -> Result<AssistantView, String> {
    let (language, zone) = {
        let mut session = assistant.lock()?;
        apply_client(&mut session, client);
        assistant.push(
            &mut session,
            EntryRole::Owner,
            EntryKind::Text,
            shown.to_owned(),
            Vec::new(),
        );
        (session.language.clone(), session.zone.clone())
    };
    let state = || app.state::<Mutex<AppRuntime>>();
    let (kind, text) = match name {
        "help" if rest.trim().is_empty() => (EntryKind::Text, help_text(&language)),
        "help" => (EntryKind::Explain, help_topic_text(&language, rest)),
        "status" => (EntryKind::Text, status_text(app, &language, &zone).await),
        "tasks" if commands::parse_tasks(rest) == commands::TasksOp::List => {
            (EntryKind::Text, tasks_text(app, &language, &zone).await)
        }
        "report" => (EntryKind::Text, report_text(app, &language, &zone).await),
        "pause" => match crate::pause_automation(app.clone(), state()) {
            Ok(_) => (
                EntryKind::Text,
                tr(
                    &language,
                    "Avtomatlashtirish pauzaga qo'yildi. Davom ettirish: /davom",
                    "Автоматизация приостановлена. Продолжить: /продолжить",
                    "Automation is paused. To continue: /resume",
                ),
            ),
            Err(error) => (EntryKind::Error, error),
        },
        "stop" => match crate::emergency_stop(app.clone(), state()) {
            Ok(_) => (
                EntryKind::Text,
                tr(
                    &language,
                    "Favqulodda to'xtatish yoqildi: hech narsa yuborilmaydi. Uni \"Avtomatlashtirish\" sahifasida o'chirasiz.",
                    "Аварийная остановка включена: ничего не отправляется. Снять её можно на странице «Автоматизация».",
                    "Emergency stop is on: nothing is sent. Clear it on the Automation page.",
                ),
            ),
            Err(error) => (EntryKind::Error, error),
        },
        "resume" => {
            let status = runtime_status(app);
            if status.emergency_stop {
                (
                    EntryKind::Error,
                    tr(
                        &language,
                        "Favqulodda to'xtatish yoqilgan. Avval uni \"Avtomatlashtirish\" sahifasida o'chiring.",
                        "Включена аварийная остановка. Сначала снимите её на странице «Автоматизация».",
                        "Emergency stop is on. Clear it on the Automation page first.",
                    ),
                )
            } else if !status.automation_paused {
                (
                    EntryKind::Text,
                    tr(
                        &language,
                        "Avtomatlashtirish allaqachon ishlayapti.",
                        "Автоматизация уже работает.",
                        "Automation is already running.",
                    ),
                )
            } else {
                let text = tr(
                    &language,
                    "Avtomatlashtirish davom ettirilsinmi? Pauzada → ishlayapti. Vazifalar va avto-javoblar yana xabar yubora boshlaydi.",
                    "Возобновить автоматизацию? На паузе → работает. Задачи и автоответы снова начнут отправлять сообщения.",
                    "Resume automation? Paused → running. Tasks and auto-replies will send messages again.",
                );
                return ask(
                    app,
                    assistant,
                    "resume",
                    control::resume_risk(),
                    text,
                    control::Pending::Resume,
                );
            }
        }
        "note" | "answers" | "ai" | "settings" | "alias" | "send" | "auto" | "tasks" => {
            match control::run(app, name, rest, &language).await {
                control::Outcome::Reply { kind, text, suggestions } => {
                    audit::record(
                        app,
                        name,
                        commands::Risk::Read,
                        &Default::default(),
                        ended(kind),
                    )
                    .await;
                    let mut session = assistant.lock()?;
                    assistant.push(&mut session, EntryRole::Assistant, kind, text, suggestions);
                    return Ok(view(app, assistant, &mut session));
                }
                control::Outcome::Ask { risk, text, action } => {
                    return ask(app, assistant, name, risk, text, action);
                }
            }
        }
        _ => return Err("this command is not available".to_owned()),
    };
    // Pause and stop keep their own risk; the rest here only read.
    let risk = match name {
        "pause" | "stop" => commands::find(name).map_or(commands::Risk::Local, |spec| spec.risk),
        _ => commands::Risk::Read,
    };
    audit::record(app, name, risk, &Default::default(), ended(kind)).await;
    let mut session = assistant.lock()?;
    assistant.push(&mut session, EntryRole::Assistant, kind, text, Vec::new());
    Ok(view(app, assistant, &mut session))
}

fn ended(kind: EntryKind) -> audit::Ended {
    if kind == EntryKind::Error { audit::Ended::Failed } else { audit::Ended::Done }
}

/// Destructive confirmations accept Yes only after this delay (ADR-0039).
const DESTRUCTIVE_DELAY_MS: i64 = 3_000;

/// The owner's Yes or No for the pending confirmation.
pub(crate) async fn confirm(
    app: &AppHandle,
    client: ClientInfo,
    id: String,
    accept: bool,
) -> Result<AssistantView, String> {
    let assistant = app.state::<Assistant>();
    // Expired or declined: (command, risk, target, how it ended).
    let mut closed = None;
    let accepted = {
        let mut session = assistant.lock()?;
        apply_client(&mut session, &client);
        let pending =
            session.confirm.take().ok_or_else(|| "there is nothing to confirm".to_owned())?;
        if pending.view.id != id {
            session.confirm = Some(pending);
            return Err("this confirmation is no longer current".to_owned());
        }
        let language = session.language.clone();
        let age = crate::telegram_now_ms() - pending.created_ms;
        if accept
            && age < CONFIRM_TTL_MS
            && pending.view.risk == commands::Risk::Destructive
            && age < DESTRUCTIVE_DELAY_MS
        {
            session.confirm = Some(pending);
            return Err("wait 3 seconds before confirming a deletion".to_owned());
        }
        if age >= CONFIRM_TTL_MS || !accept {
            let (text, kind, ended) = if age >= CONFIRM_TTL_MS {
                (
                    tr(
                        &language,
                        "Tasdiqlash muddati (10 daqiqa) tugadi. Buyruqni qayta yozing.",
                        "Время подтверждения (10 минут) истекло. Напишите команду ещё раз.",
                        "The confirmation expired (10 minutes). Type the command again.",
                    ),
                    EntryKind::Error,
                    audit::Ended::Expired,
                )
            } else {
                (
                    tr(&language, "Bekor qilindi.", "Отменено.", "Cancelled."),
                    EntryKind::Text,
                    audit::Ended::Cancelled,
                )
            };
            assistant.push(&mut session, EntryRole::Notice, kind, text, Vec::new());
            closed =
                Some((pending.view.command, pending.view.risk, pending.action.target(), ended));
            None
        } else {
            Some((pending.view.command, pending.view.risk, pending.action, language))
        }
    };
    let Some((command, risk, action, language)) = accepted else {
        if let Some((command, risk, target, ended)) = closed {
            audit::record(app, command, risk, &target, ended).await;
        }
        let mut session = assistant.lock()?;
        return Ok(view(app, &assistant, &mut session));
    };
    if let control::Pending::Send(draft) = action {
        return hold_send(app, &assistant, draft, &language).await;
    }
    let target = action.target();
    let applied = control::apply(app, action, &language).await;
    audit::record(app, command, risk, &target, ended(applied.kind)).await;
    let mut session = assistant.lock()?;
    assistant.push(&mut session, EntryRole::Assistant, applied.kind, applied.text, Vec::new());
    session.client_action = applied.client;
    Ok(view(app, &assistant, &mut session))
}

// ---- /send: hold, cancel, retry ----

async fn hold_send(
    app: &AppHandle,
    assistant: &Assistant,
    draft: outgoing::SendDraft,
    language: &str,
) -> Result<AssistantView, String> {
    let key = outgoing::new_key()?;
    {
        let mut session = assistant.lock()?;
        if session.outgoing.as_ref().is_some_and(outgoing::Outgoing::is_active) {
            let text = tr(
                language,
                "Oldingi xabar hali yuborilmoqda. U tugagach qayta yozing.",
                "Предыдущее сообщение ещё отправляется. Повторите после него.",
                "The previous message is still being sent. Try again after it.",
            );
            assistant.push(&mut session, EntryRole::Notice, EntryKind::Error, text, Vec::new());
            return Ok(view(app, assistant, &mut session));
        }
        let text = format!(
            "{} {}.",
            tr(
                language,
                "10 soniyadan keyin yuboriladi:",
                "Будет отправлено через 10 секунд:",
                "Sending in 10 seconds to",
            ),
            draft.title
        );
        session.outgoing =
            Some(outgoing::Outgoing::new(key.clone(), draft, crate::telegram_now_ms()));
        assistant.push(&mut session, EntryRole::Assistant, EntryKind::Text, text, Vec::new());
    }
    let timer_app = app.clone();
    tauri::async_runtime::spawn(async move {
        let wait = u64::try_from(outgoing::HOLD_MS).unwrap_or(10_000) + 50;
        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        let _ = fire_send(&timer_app, &key, false).await;
    });
    let mut session = assistant.lock()?;
    Ok(view(app, assistant, &mut session))
}

/// Sends the held message once its hold is over (or a failed one again).
async fn fire_send(app: &AppHandle, key: &str, retry: bool) -> Result<(), String> {
    let assistant = app.state::<Assistant>();
    let (draft, language) = {
        let mut session = assistant.lock()?;
        let language = session.language.clone();
        let Some(held) = session.outgoing.as_mut() else { return Ok(()) };
        let draft =
            if retry { held.retry(key) } else { held.take_due(key, crate::telegram_now_ms()) };
        (draft, language)
    };
    let Some(draft) = draft else { return Ok(()) };
    outgoing::notify_window(app);
    let result = outgoing::deliver(app, &draft).await;
    let ended = if result.is_ok() { audit::Ended::Done } else { audit::Ended::Failed };
    {
        let mut session = assistant.lock()?;
        let text = match &result {
            Ok(()) => format!(
                "{} {}.",
                tr(
                    &language,
                    "Yuborildi — Telegram xabarni qabul qildi:",
                    "Отправлено — Telegram принял сообщение:",
                    "Sent — Telegram accepted the message for",
                ),
                draft.title
            ),
            Err(reason) => format!(
                "{} {}: {reason}",
                tr(&language, "Yuborilmadi", "Не отправлено", "Not sent to"),
                draft.title
            ),
        };
        let kind = if result.is_ok() { EntryKind::Created } else { EntryKind::Error };
        if let Some(held) = session.outgoing.as_mut() {
            held.finish(key, result);
        }
        assistant.push(&mut session, EntryRole::Assistant, kind, text, Vec::new());
    }
    let target = audit::Target::chat(&draft.account, &draft.chat);
    audit::record(app, "send", commands::Risk::People, &target, ended).await;
    outgoing::notify_window(app);
    Ok(())
}

pub(crate) async fn cancel_send(
    app: &AppHandle,
    client: ClientInfo,
    key: String,
) -> Result<AssistantView, String> {
    let assistant = app.state::<Assistant>();
    let target = {
        let mut session = assistant.lock()?;
        apply_client(&mut session, &client);
        let language = session.language.clone();
        let held =
            session.outgoing.as_mut().ok_or_else(|| "there is no message to cancel".to_owned())?;
        let target = audit::Target::chat(&held.draft.account, &held.draft.chat);
        let changed = held.cancel(&key).map_err(ToOwned::to_owned)?;
        if changed {
            let text = tr(
                &language,
                "Bekor qilindi, xabar yuborilmadi.",
                "Отменено, сообщение не отправлено.",
                "Cancelled; the message was not sent.",
            );
            assistant.push(&mut session, EntryRole::Notice, EntryKind::Text, text, Vec::new());
        }
        changed.then_some(target)
    };
    if let Some(target) = target {
        audit::record(app, "send", commands::Risk::People, &target, audit::Ended::Cancelled).await;
    }
    let mut session = assistant.lock()?;
    Ok(view(app, &assistant, &mut session))
}

pub(crate) async fn retry_send(
    app: &AppHandle,
    client: ClientInfo,
    key: String,
) -> Result<AssistantView, String> {
    let assistant = app.state::<Assistant>();
    {
        let mut session = assistant.lock()?;
        apply_client(&mut session, &client);
    }
    fire_send(app, &key, true).await?;
    let mut session = assistant.lock()?;
    Ok(view(app, &assistant, &mut session))
}

pub(crate) async fn history(app: &AppHandle) -> Result<Vec<audit::HistoryRow>, String> {
    audit::list(app).await
}

/// Turns the AI's note proposal into a before → after card for [Save].
async fn propose_note(app: &AppHandle, assistant: &Assistant) -> Result<(), String> {
    let (proposal, language) = {
        let mut session = assistant.lock()?;
        (session.note_proposal.take(), session.language.clone())
    };
    let Some(proposal) = proposal else { return Ok(()) };
    match control::propose_note(app, proposal, &language).await {
        control::Outcome::Reply { kind, text, suggestions } => {
            let mut session = assistant.lock()?;
            assistant.push(&mut session, EntryRole::Assistant, kind, text, suggestions);
        }
        control::Outcome::Ask { risk, text, action } => {
            ask(app, assistant, "note", risk, text, action)?;
        }
    }
    Ok(())
}

/// Turns the AI's message to send now into the `/send` confirmation card.
async fn propose_send(app: &AppHandle, assistant: &Assistant) -> Result<(), String> {
    let (proposal, language) = {
        let mut session = assistant.lock()?;
        (session.send_proposal.take(), session.language.clone())
    };
    let Some(proposal) = proposal else { return Ok(()) };
    match control::propose_send(app, proposal, &language).await {
        control::Outcome::Reply { kind, text, suggestions } => {
            let mut session = assistant.lock()?;
            assistant.push(&mut session, EntryRole::Assistant, kind, text, suggestions);
        }
        control::Outcome::Ask { risk, text, action } => {
            ask(app, assistant, "send", risk, text, action)?;
        }
    }
    Ok(())
}

/// Shows an inline confirmation for exactly `action`.
fn ask(
    app: &AppHandle,
    assistant: &Assistant,
    command: &'static str,
    risk: commands::Risk,
    text: String,
    action: control::Pending,
) -> Result<AssistantView, String> {
    let mut session = assistant.lock()?;
    let id = format!("c{}", assistant.next_entry.fetch_add(1, Ordering::Relaxed));
    session.confirm = Some(Confirm {
        view: ConfirmView { id, command, risk, text },
        created_ms: crate::telegram_now_ms(),
        action,
    });
    Ok(view(app, assistant, &mut session))
}

pub(crate) fn command_list(language: &str) -> Vec<commands::CommandInfo> {
    commands::list(language)
}

// ---- IPC operations ----

pub(crate) async fn get_view(app: &AppHandle, client: ClientInfo) -> Result<AssistantView, String> {
    let assistant = app.state::<Assistant>();
    let mut session = assistant.lock()?;
    apply_client(&mut session, &client);
    Ok(view(app, &assistant, &mut session))
}

pub(crate) async fn send(
    app: &AppHandle,
    client: ClientInfo,
    text: String,
) -> Result<AssistantView, String> {
    let assistant = app.state::<Assistant>();
    let text = text.trim().to_owned();
    if text.is_empty() {
        return get_view(app, client).await;
    }
    if text.chars().count() > MAX_MESSAGE_CHARS {
        return Err(format!("a message can have at most {MAX_MESSAGE_CHARS} characters"));
    }
    // Key-like text never reaches the AI or the transcript (ADR-0039).
    if commands::looks_like_secret(&text) {
        let mut session = assistant.lock()?;
        apply_client(&mut session, &client);
        let message = say(&session.language, "secret").to_owned();
        assistant.push(&mut session, EntryRole::Notice, EntryKind::Error, message, Vec::new());
        return Ok(view(app, &assistant, &mut session));
    }
    let shown = text.clone();
    let text = match commands::parse(&shown) {
        commands::Parsed::Plain => text,
        commands::Parsed::Unknown { near } => {
            return command_reply(app, &assistant, &client, &shown, |language| {
                (EntryKind::Error, unknown_command_text(language, &near))
            });
        }
        commands::Parsed::Known { spec, rest } => match spec.readiness {
            commands::Readiness::Now => {
                return run_command(app, &assistant, &client, spec.name, rest, &shown).await;
            }
            commands::Readiness::Page => {
                return command_reply(app, &assistant, &client, &shown, |language| {
                    (EntryKind::Text, page_only_text(language, spec.name))
                });
            }
            commands::Readiness::Form if rest.is_empty() => {
                return command_reply(app, &assistant, &client, &shown, |language| {
                    (EntryKind::Question, form_prompt_text(language, spec.name))
                });
            }
            commands::Readiness::Form if spec.name == "mission" => {
                format!("A conversation task with one person (owner's command /mission): {rest}")
            }
            commands::Readiness::Form => rest.to_owned(),
        },
    };
    let has_report = {
        let mut session = assistant.lock()?;
        apply_client(&mut session, &client);
        let account = ready_account(app);
        evaluate(&mut session, account.as_ref());
        session.report.as_ref().map(|report| report.id.clone())
    };
    if is_create_command(&text)
        && let Some(report_id) = has_report
    {
        {
            let mut session = assistant.lock()?;
            session.turns.push((Speaker::Owner, text));
            assistant.push(&mut session, EntryRole::Owner, EntryKind::Text, shown, Vec::new());
        }
        return create(app, client, report_id).await;
    }
    let _busy = assistant.begin()?;
    let generation = assistant.generation.load(Ordering::SeqCst);
    {
        let mut session = assistant.lock()?;
        let topics = guide::select(&text);
        session.turns.push((Speaker::Owner, text));
        assistant.push(&mut session, EntryRole::Owner, EntryKind::Text, shown, Vec::new());
        if !ai_available(app) {
            // Without AI the guide still answers how-to questions (ADR-0043).
            if let Some(text) = guide::text_for(&session.language, &topics) {
                assistant.push(
                    &mut session,
                    EntryRole::Assistant,
                    EntryKind::Explain,
                    text,
                    Vec::new(),
                );
            }
            let message = say(&session.language, "no_ai").to_owned();
            assistant.push(&mut session, EntryRole::Notice, EntryKind::Error, message, Vec::new());
            return Ok(view(app, &assistant, &mut session));
        }
    }
    let result = ai_step(app, &assistant, generation, None).await;
    match result {
        Ok(kind) => {
            settle(app, &assistant, generation, kind).await?;
            if kind == Some(PlanKind::Note) {
                propose_note(app, &assistant).await?;
            }
            if kind == Some(PlanKind::Send) {
                propose_send(app, &assistant).await?;
            }
        }
        Err(error) => {
            let mut session = assistant.lock()?;
            assistant.push(&mut session, EntryRole::Notice, EntryKind::Error, error, Vec::new());
        }
    }
    let mut session = assistant.lock()?;
    Ok(view(app, &assistant, &mut session))
}

/// The owner edits a draft in the form (or adds one with `draft: "new"`).
pub(crate) async fn edit(
    app: &AppHandle,
    client: ClientInfo,
    patch: DraftPatch,
) -> Result<AssistantView, String> {
    let assistant = app.state::<Assistant>();
    {
        let mut session = assistant.lock()?;
        apply_client(&mut session, &client);
        let mut next = session.next_draft;
        draft::apply_patch(&mut session.drafts, &patch, &mut next)?;
        session.next_draft = next;
        session.report = None;
    }
    resolve_session(app, &assistant).await?;
    let mut session = assistant.lock()?;
    Ok(view(app, &assistant, &mut session))
}

/// Everything the owner may pick for a slot: the card's candidates, or for
/// a name that was not found, the eligible chats or group members.
pub(crate) async fn options(
    app: &AppHandle,
    draft_id: &str,
    slot: &str,
) -> Result<Vec<Candidate>, String> {
    let assistant = app.state::<Assistant>();
    let draft = assistant
        .lock()?
        .drafts
        .iter()
        .find(|draft| draft.id == draft_id)
        .cloned()
        .ok_or_else(|| "the task draft was not found".to_owned())?;
    let offered = draft::offered(&draft, slot);
    if !offered.is_empty() {
        return Ok(offered);
    }
    let account = ready_account(app).ok_or_else(|| "Telegram is not connected".to_owned())?;
    if slot == "group" {
        return find_groups(app, &account, None).await;
    }
    let in_group =
        draft.kind == Some(DraftKind::CheckIn) && draft.delivery == Some(Delivery::Group);
    if in_group {
        let group = draft
            .group
            .as_ref()
            .and_then(NameRef::resolved)
            .ok_or_else(|| "choose the group first".to_owned())?
            .0;
        return group_members(app, &account, group).await;
    }
    let handle = handle(app)?;
    let me = owner_id(app, &account).await;
    let chats = handle.list_chats(&account).await.map_err(crate::map_telegram_transport_error)?;
    Ok(chats
        .into_iter()
        .filter(|chat| chat.kind == ChatKind::Direct)
        .filter_map(|chat| {
            let id = chat
                .remote_chat_id
                .as_str()
                .parse::<i64>()
                .ok()
                .filter(|id| *id > 0 && Some(*id) != me)?;
            Some(Candidate {
                id,
                name: chat.title.as_str().to_owned(),
                username: None,
                last_message_ms: None,
            })
        })
        .take(MAX_OPTIONS)
        .collect())
}

/// The owner picks a candidate; Rust checks it was really offered.
pub(crate) async fn choose(
    app: &AppHandle,
    client: ClientInfo,
    draft_id: String,
    slot: String,
    candidate_id: i64,
) -> Result<AssistantView, String> {
    let allowed = options(app, &draft_id, &slot).await?;
    let candidate = allowed
        .into_iter()
        .find(|candidate| candidate.id == candidate_id)
        .ok_or_else(|| "this choice is not available".to_owned())?;
    if slot != "group" {
        let draft_kind = app
            .state::<Assistant>()
            .lock()?
            .drafts
            .iter()
            .find(|d| d.id == draft_id)
            .and_then(|d| d.kind);
        let direct = draft_kind == Some(DraftKind::Conversation)
            || app
                .state::<Assistant>()
                .lock()?
                .drafts
                .iter()
                .any(|d| d.id == draft_id && d.delivery == Some(Delivery::Direct));
        if direct {
            let account =
                ready_account(app).ok_or_else(|| "Telegram is not connected".to_owned())?;
            let chat = RemoteId::new(candidate.id.to_string())
                .map_err(|_| "the chat is invalid".to_owned())?;
            if !handle(app)?.is_private_chat_with_person(&account, &chat).await.unwrap_or(false) {
                return Err("this chat is not a one-to-one chat with a person".to_owned());
            }
        }
    }
    let assistant = app.state::<Assistant>();
    {
        let mut session = assistant.lock()?;
        apply_client(&mut session, &client);
        let draft = session
            .drafts
            .iter_mut()
            .find(|draft| draft.id == draft_id)
            .ok_or_else(|| "the task draft was not found".to_owned())?;
        let query = if slot == "group" {
            draft.group.as_ref().map(|group| group.query.clone())
        } else {
            slot.parse::<usize>().ok().and_then(|at| draft.people.get(at)).map(|p| p.query.clone())
        };
        let chosen = candidate.id;
        draft::choose(draft, &slot, candidate)?;
        session.report = None;
        drop(session);
        // The next time this name comes up, this choice is offered first.
        if let Some(query) = query {
            people::remember_choice(app, &query, chosen);
        }
    }
    resolve_session(app, &assistant).await?;
    let generation = assistant.generation.load(Ordering::SeqCst);
    settle(app, &assistant, generation, None).await?;
    let mut session = assistant.lock()?;
    Ok(view(app, &assistant, &mut session))
}

/// Drops a person row (`slot` = index) or a whole draft (`slot` = "draft").
pub(crate) async fn drop_item(
    app: &AppHandle,
    client: ClientInfo,
    draft_id: String,
    slot: String,
) -> Result<AssistantView, String> {
    let assistant = app.state::<Assistant>();
    let mut session = assistant.lock()?;
    apply_client(&mut session, &client);
    let index = session
        .drafts
        .iter()
        .position(|draft| draft.id == draft_id)
        .ok_or_else(|| "the task draft was not found".to_owned())?;
    if slot == "draft" {
        session.drafts.remove(index);
    } else {
        let at: usize = slot.parse().map_err(|_| "the row is invalid".to_owned())?;
        if at >= session.drafts[index].people.len() {
            return Err("the row is invalid".to_owned());
        }
        session.drafts[index].people.remove(at);
    }
    session.report = None;
    Ok(view(app, &assistant, &mut session))
}

pub(crate) async fn cancel(app: &AppHandle, client: ClientInfo) -> Result<AssistantView, String> {
    let assistant = app.state::<Assistant>();
    assistant.generation.fetch_add(1, Ordering::SeqCst);
    let mut session = assistant.lock()?;
    // A held message stays: it is cancelled only with its own button.
    let held = session.outgoing.take();
    *session = Session::default();
    session.outgoing = held;
    apply_client(&mut session, &client);
    Ok(view(app, &assistant, &mut session))
}

/// Creates every task of the current report, all or none.
pub(crate) async fn create(
    app: &AppHandle,
    client: ClientInfo,
    report_id: String,
) -> Result<AssistantView, String> {
    let assistant = app.state::<Assistant>();
    let account = ready_account(app);
    let (built, zone) = {
        let mut session = assistant.lock()?;
        apply_client(&mut session, &client);
        let missing = evaluate(&mut session, account.as_ref());
        if !missing.is_empty()
            || session.report.as_ref().map(|report| report.id.as_str()) != Some(report_id.as_str())
        {
            return Err(
                "the report changed; check the new report and press Create again".to_owned()
            );
        }
        let now = now();
        let built: Result<Vec<Built>, String> = session
            .drafts
            .iter()
            .map(|draft| {
                draft::build(draft, account.as_ref(), &session.zone, now)
                    .map_err(|_| "a task is incomplete".to_owned())
            })
            .collect();
        (built?, session.zone.clone())
    };
    // The same Telegram checks as the Tasks page (fail closed).
    for task in &built {
        crate::telegram_check_ins::validate_task(app, &task.action).await?;
    }
    let created_at = crate::scheduler_timestamp()?;
    let timezone = wall_e_core::TimeZoneId::new(zone.name.clone())
        .map_err(|_| "the time zone is not valid".to_owned())?;
    let mut tasks = Vec::new();
    for task in built {
        let first = draft::rfc3339(task.first_run)
            .ok_or_else(|| "the first run time is invalid".to_owned())?;
        tasks.push(ScheduledTask {
            id: crate::new_task_id()?,
            name: task.name,
            schedule: task.schedule,
            action: task.action,
            state: ScheduledTaskState::Enabled,
            timezone: timezone.clone(),
            next_due_at: Some(
                UtcTimestamp::parse(&first)
                    .map_err(|_| "the first run time is invalid".to_owned())?,
            ),
            revision: 0,
            created_at: created_at.clone(),
            updated_at: created_at.clone(),
        });
    }
    let state = app.state::<Mutex<AppRuntime>>();
    crate::task_repository(&state)?
        .create_tasks_together(&tasks)
        .await
        .map_err(crate::map_task_port_error)?;
    assistant.generation.fetch_add(1, Ordering::SeqCst);
    let ids: Vec<&str> = tasks.iter().map(|task| task.id.as_str()).collect();
    audit::record(
        app,
        "task",
        commands::Risk::People,
        &audit::Target::ids(&ids),
        audit::Ended::Done,
    )
    .await;
    let mut session = assistant.lock()?;
    let language = session.language.clone();
    let held = session.outgoing.take();
    *session = Session { zone, language: language.clone(), outgoing: held, ..Session::default() };
    let names: Vec<String> = tasks.iter().map(|task| format!("• {}", task.name)).collect();
    let text = format!("{}\n{}", say(&language, "created"), names.join("\n"));
    assistant.push(&mut session, EntryRole::Notice, EntryKind::Created, text, Vec::new());
    Ok(view(app, &assistant, &mut session))
}

/// Lets the owner pick an Excel or Word file and reads it locally.
pub(crate) async fn attach(
    app: &AppHandle,
    client: ClientInfo,
    text: Option<String>,
) -> Result<AssistantView, String> {
    use tauri_plugin_dialog::DialogExt;

    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog().file().add_filter("Excel / Word", &["xlsx", "docx"]).pick_file(move |path| {
        let _ = sender.send(path);
    });
    let Some(picked) = receiver.await.map_err(|_| "the file dialog was closed".to_owned())? else {
        return get_view(app, client).await;
    };
    let path =
        picked.into_path().map_err(|_| "the selected file is not a local file".to_owned())?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().chars().take(80).collect::<String>())
        .unwrap_or_default();
    let extension =
        path.extension().map(|ext| ext.to_string_lossy().to_lowercase()).unwrap_or_default();
    let bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let meta = std::fs::metadata(&path).map_err(|_| "the file could not be read".to_owned())?;
        if meta.len() > files::MAX_FILE_BYTES {
            return Err("the file is larger than 2 MB".to_owned());
        }
        std::fs::read(&path).map_err(|_| "the file could not be read".to_owned())
    })
    .await
    .map_err(|_| "the file could not be read".to_owned())??;
    let attachment = match extension.as_str() {
        "xlsx" => files::read_xlsx(&bytes)?,
        "docx" => files::read_docx(&bytes)?,
        _ => return Err("choose an .xlsx or .docx file".to_owned()),
    };
    let assistant = app.state::<Assistant>();
    let _busy = assistant.begin()?;
    let generation = assistant.generation.load(Ordering::SeqCst);
    let instruction = text.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
    let needs_ai = {
        let mut session = assistant.lock()?;
        apply_client(&mut session, &client);
        let label = format!("📎 {name}");
        let owner_text = match &instruction {
            Some(text) => format!("{label}\n{text}"),
            None => label,
        };
        session.turns.push((Speaker::Owner, owner_text.clone()));
        assistant.push(&mut session, EntryRole::Owner, EntryKind::Text, owner_text, Vec::new());
        match attachment {
            Attachment::Template { rows, columns } => {
                if session.drafts.len() + rows.len() > draft::MAX_DRAFTS {
                    return Err(format!(
                        "at most {} tasks can be prepared at once",
                        draft::MAX_DRAFTS
                    ));
                }
                let mut next = session.next_draft;
                for row in &rows {
                    let id = draft::apply_patch(&mut session.drafts, &row.patch, &mut next)?;
                    if let Some(draft) =
                        id.and_then(|id| session.drafts.iter_mut().find(|draft| draft.id == id))
                    {
                        draft.source = Some(format!("Excel row {}", row.row));
                    }
                }
                session.next_draft = next;
                // The AI sees only a summary, never the cells.
                session.attachment = Some(format!(
                    "Excel template \"{name}\" with columns [{}]: {} rows became drafts (marked with source).",
                    columns.join(", "),
                    rows.len()
                ));
                let message = say(&session.language, "template").to_owned();
                assistant.push(
                    &mut session,
                    EntryRole::Assistant,
                    EntryKind::Text,
                    message,
                    Vec::new(),
                );
                instruction.is_some()
            }
            Attachment::Text { text, truncated } => {
                let mut data = text;
                if truncated {
                    data.push_str("\n[the file was cut to its first part]");
                }
                session.attachment = Some(data);
                let message = format!("{}: {name}", say(&session.language, "file"));
                assistant.push(
                    &mut session,
                    EntryRole::Notice,
                    EntryKind::Text,
                    message,
                    Vec::new(),
                );
                true
            }
        }
    };
    resolve_session(app, &assistant).await?;
    if needs_ai {
        if ai_available(app) {
            match ai_step(app, &assistant, generation, None).await {
                Ok(kind) => settle(app, &assistant, generation, kind).await?,
                Err(error) => {
                    let mut session = assistant.lock()?;
                    assistant.push(
                        &mut session,
                        EntryRole::Notice,
                        EntryKind::Error,
                        error,
                        Vec::new(),
                    );
                }
            }
        } else {
            let mut session = assistant.lock()?;
            let message = say(&session.language, "no_ai").to_owned();
            assistant.push(&mut session, EntryRole::Notice, EntryKind::Error, message, Vec::new());
        }
    } else {
        settle(app, &assistant, generation, None).await?;
    }
    let mut session = assistant.lock()?;
    Ok(view(app, &assistant, &mut session))
}

/// Saves the Excel template where the owner chooses.
pub(crate) async fn save_template(app: &AppHandle, language: String) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;

    let (header, example): ([&str; 5], [&str; 5]) = match language.as_str() {
        "ru" => (
            ["Имя", "Telegram", "Задача", "День/Время", "Срок"],
            ["Азиз Каримов", "@aziz_k", "Прислать отчёт о продажах", "каждый день 9:00", "18:00"],
        ),
        "en" => (
            ["Name", "Telegram", "Task", "Day/Time", "Deadline"],
            ["Aziz Karimov", "@aziz_k", "Send the sales report", "daily 9:00", "18:00"],
        ),
        _ => (
            ["Ism", "Telegram", "Topshiriq", "Kun/Vaqt", "Muddat"],
            ["Aziz Karimov", "@aziz_k", "Savdo hisobotini yuboring", "har kuni 9:00", "18:00"],
        ),
    };
    let bytes = files::template_xlsx(&header, &example)?;
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file().set_file_name("wall-e-tasks-template.xlsx");
    if let Ok(downloads) = app.path().download_dir() {
        dialog = dialog.set_directory(downloads);
    }
    dialog.save_file(move |path| {
        let _ = sender.send(path);
    });
    let Some(path) = receiver.await.map_err(|_| "the save dialog was closed".to_owned())? else {
        return Ok(false);
    };
    let path =
        path.into_path().map_err(|_| "the selected location is not a local file".to_owned())?;
    tokio::task::spawn_blocking(move || std::fs::write(path, bytes))
        .await
        .map_err(|_| "the template could not be saved".to_owned())?
        .map_err(|_| "the template could not be saved".to_owned())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_commands_are_exact() {
        assert!(is_create_command("Yarat"));
        assert!(is_create_command(" create! "));
        assert!(is_create_command("создать"));
        assert!(!is_create_command("yarat va yubor"));
        assert!(!is_create_command("please create"));
    }

    #[test]
    fn the_report_follows_the_drafts_and_any_edit_replaces_it() {
        let mut session = Session::default();
        let mut next = 0;
        let patch: DraftPatch = serde_json::from_value(serde_json::json!({
            "kind": "notification", "body": "Hisobotni tekshir",
            "schedule": {"repeat": "daily", "time": "09:00"}
        }))
        .unwrap();
        draft::apply_patch(&mut session.drafts, &patch, &mut next).unwrap();
        assert!(evaluate(&mut session, None).is_empty());
        let first = session.report.clone().unwrap();
        assert_eq!(first.total_tasks, 1);
        assert_eq!(first.tasks[0].next_runs.len(), 3);
        // Nothing changed: the same report stays valid.
        evaluate(&mut session, None);
        assert_eq!(session.report.as_ref().unwrap().id, first.id);
        let edit: DraftPatch =
            serde_json::from_value(serde_json::json!({"draft": "d1", "body": "Boshqa matn"}))
                .unwrap();
        draft::apply_patch(&mut session.drafts, &edit, &mut next).unwrap();
        evaluate(&mut session, None);
        assert_ne!(session.report.as_ref().unwrap().id, first.id);
        // A missing value removes the report altogether.
        let broken: DraftPatch = serde_json::from_value(
            serde_json::json!({"draft": "d1", "schedule": {"time": "25:00"}}),
        )
        .unwrap();
        draft::apply_patch(&mut session.drafts, &broken, &mut next).unwrap();
        assert!(!evaluate(&mut session, None).is_empty());
        assert!(session.report.is_none());
    }

    #[test]
    fn everyone_skips_admins_and_loads_once_for_the_same_group() {
        let member = |id: i64, name: &str| Candidate {
            id,
            name: name.to_owned(),
            username: None,
            last_message_ms: None,
        };
        let refs = everyone_refs(&[
            (member(1, "Aziz"), false),
            (member(2, "Admin"), true),
            (member(3, "Vali"), false),
        ]);
        assert_eq!(refs.iter().map(|r| r.query.as_str()).collect::<Vec<_>>(), ["Aziz", "Vali"]);
        let mut session = Session::default();
        let mut next = 0;
        let patch: DraftPatch = serde_json::from_value(serde_json::json!({
            "kind": "check_in", "delivery": "group", "group": "Savdo", "everyone": true
        }))
        .unwrap();
        draft::apply_patch(&mut session.drafts, &patch, &mut next).unwrap();
        session.drafts[0].group = Some(NameRef {
            query: "Savdo".into(),
            state: RefState::Resolved { id: -100, name: "Savdo".into() },
        });
        let mut loaded = session.drafts.clone();
        loaded[0].people = refs;
        loaded[0].everyone_loaded = true;
        merge_resolutions(&mut session, loaded.clone());
        assert_eq!(session.drafts[0].people.len(), 2);
        assert!(!session.drafts[0].has_pending());
        // A list loaded for another group is not taken.
        let mut other = Session::default();
        draft::apply_patch(&mut other.drafts, &patch, &mut next).unwrap();
        other.drafts[0].group = Some(NameRef {
            query: "Savdo".into(),
            state: RefState::Resolved { id: -200, name: "Savdo".into() },
        });
        merge_resolutions(&mut other, loaded);
        assert!(other.drafts[0].people.is_empty());
    }

    #[test]
    fn searched_names_do_not_overwrite_owner_changes() {
        let mut session = Session::default();
        let mut next = 0;
        let patch: DraftPatch = serde_json::from_value(serde_json::json!({
            "kind": "conversation", "people": ["Aziz"], "goal": "x"
        }))
        .unwrap();
        draft::apply_patch(&mut session.drafts, &patch, &mut next).unwrap();
        let mut searched = session.drafts.clone();
        searched[0].people[0].state = RefState::Resolved { id: 5, name: "Aziz K".into() };
        // Meanwhile the owner replaced the person.
        let change: DraftPatch =
            serde_json::from_value(serde_json::json!({"draft": "d1", "people": ["Vali"]})).unwrap();
        draft::apply_patch(&mut session.drafts, &change, &mut next).unwrap();
        merge_resolutions(&mut session, searched);
        assert_eq!(session.drafts[0].people[0].query, "Vali");
        assert_eq!(session.drafts[0].people[0].state, RefState::Pending);
    }
}
