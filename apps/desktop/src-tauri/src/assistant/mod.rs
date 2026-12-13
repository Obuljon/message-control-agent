//! The task assistant (ADR-0038): an ordinary AI chat that can also fill in
//! task forms. Rust owns the drafts, searches Telegram for the names the
//! owner gives, decides what is missing, builds the final report and creates
//! tasks only on the owner's Create command. The conversation and drafts
//! live in memory only.

pub(crate) mod draft;
mod files;
mod plan;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use time::OffsetDateTime;
use wall_e_adapter_telegram::TelegramNotifyTarget;
use wall_e_core::models::ChatKind;
use wall_e_core::{
    AccountId, RemoteId, ScheduledTask, ScheduledTaskState, TaskAction, UtcTimestamp,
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
}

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
async fn resolve_pending(app: &AppHandle, mut drafts: Vec<Draft>) -> Vec<Draft> {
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
                group.state = draft::resolution(
                    find_groups(app, &account, Some(&group.query)).await.unwrap_or_default(),
                );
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
                let query = person.query.trim_start_matches('@').to_owned();
                let found: Vec<Candidate> = members
                    .iter()
                    .filter(|member| draft::name_matches(&query, &member.name))
                    .cloned()
                    .collect();
                person.state = draft::resolution(found);
            }
        } else if draft.delivery.is_some() || draft.kind == Some(DraftKind::Conversation) {
            for person in draft.people.iter_mut().filter(|person| person.state == RefState::Pending)
            {
                person.state = draft::resolution(
                    find_people(app, &account, &person.query).await.unwrap_or_default(),
                );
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
    let resolved = resolve_pending(app, drafts).await;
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
            session.turns.push((Speaker::Owner, text.clone()));
            assistant.push(&mut session, EntryRole::Owner, EntryKind::Text, text, Vec::new());
        }
        return create(app, client, report_id).await;
    }
    let _busy = assistant.begin()?;
    let generation = assistant.generation.load(Ordering::SeqCst);
    {
        let mut session = assistant.lock()?;
        session.turns.push((Speaker::Owner, text.clone()));
        assistant.push(&mut session, EntryRole::Owner, EntryKind::Text, text, Vec::new());
        if !ai_available(app) {
            let message = say(&session.language, "no_ai").to_owned();
            assistant.push(&mut session, EntryRole::Notice, EntryKind::Error, message, Vec::new());
            return Ok(view(app, &assistant, &mut session));
        }
    }
    let result = ai_step(app, &assistant, generation, None).await;
    match result {
        Ok(kind) => settle(app, &assistant, generation, kind).await?,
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
        draft::choose(draft, &slot, candidate)?;
        session.report = None;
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
    *session = Session::default();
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
    let mut session = assistant.lock()?;
    let language = session.language.clone();
    *session = Session { zone, language: language.clone(), ..Session::default() };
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
