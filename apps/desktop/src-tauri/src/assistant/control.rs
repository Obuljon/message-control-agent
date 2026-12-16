//! Chat commands that change something (ADR-0039 steps 2–5): `/note`,
//! `/answers`, `/ai`, `/settings`, `/alias`, `/send`, `/auto` and the
//! `/tasks` actions. Reading runs at once; every change is shown as
//! before → after and applied only after the owner's Yes, through the same
//! IPC functions the pages use. The "before" value is kept and checked again
//! at Yes: if it changed meanwhile, nothing is applied.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use time::{OffsetDateTime, PrimitiveDateTime};
use wall_e_core::models::ChatKind;
use wall_e_runtime::RuntimeSettings;

use wall_e_core::scheduler::{ScheduledTask, ScheduledTaskState};
use wall_e_core::{TaskId, ports::TaskRepository};

use super::audit::Target;
use super::commands::{
    self, AiOp, AliasOp, AnswersOp, AutoOp, ChatModeWord, NoteOp, Risk, SettingOp, TasksOp,
    match_titles, parse_ai, parse_alias, parse_answers, parse_auto, parse_note, parse_send,
    parse_settings, parse_tasks, pick,
};
use super::memory::Alias;
use super::outgoing::{self, SendDraft};
use super::{EntryKind, handle, ready_account, tr};
use crate::AppRuntime;
use crate::ai_answers::AnswerEntry;
use crate::ai_connections::{
    AUTO_REPLY_MAX_DELAY_SECONDS, AUTO_REPLY_MIN_DELAY_SECONDS, AiConnection, AiConnectionInput,
    AutoReplySettings, TelegramAiAccess, TelegramChatAiMode,
};
use crate::chat_note::{ChatNote, NoteField};

/// Settings that live in the window (language, theme): Rust only tells the
/// window to apply them after the owner's Yes.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct ClientAction {
    kind: &'static str,
    value: &'static str,
}

pub(super) enum Pending {
    Resume,
    Note {
        account: String,
        chat: String,
        title: String,
        before: String,
        after: String,
    },
    Answers {
        before: Vec<AnswerEntry>,
        after: Vec<AnswerEntry>,
    },
    Runtime {
        before: RuntimeSettings,
        after: RuntimeSettings,
    },
    Autostart {
        before: bool,
        after: bool,
    },
    AutoReply {
        before: AutoReplySettings,
        after: AutoReplySettings,
    },
    AiUpdate {
        before: AiConnection,
        after: AiConnectionInput,
    },
    AiMove {
        order: Vec<String>,
        id: String,
        up: bool,
    },
    Aliases {
        before: Vec<Alias>,
        after: Vec<Alias>,
    },
    Client(ClientAction),
    /// Held and sent by `outgoing` after Yes, never by [`apply`].
    Send(SendDraft),
    ChatMode {
        account: String,
        chat: String,
        before: Option<TelegramChatAiMode>,
        after: TelegramChatAiMode,
    },
    TaskState {
        id: TaskId,
        updated_at: String,
        after: ScheduledTaskState,
    },
    TaskRun {
        id: TaskId,
        updated_at: String,
    },
    TaskDelete {
        id: TaskId,
        updated_at: String,
    },
}

impl Pending {
    /// What the history row names: IDs only.
    pub(super) fn target(&self) -> Target {
        match self {
            Self::Note { account, chat, .. } | Self::ChatMode { account, chat, .. } => {
                Target::chat(account, chat)
            }
            Self::Send(draft) => Target::chat(&draft.account, &draft.chat),
            Self::AiUpdate { before, .. } => Target::ids(&[before.id.as_str()]),
            Self::AiMove { id, .. } => Target::ids(&[id.as_str()]),
            Self::TaskState { id, .. } | Self::TaskRun { id, .. } | Self::TaskDelete { id, .. } => {
                Target::ids(&[id.as_str()])
            }
            Self::Resume
            | Self::Answers { .. }
            | Self::Runtime { .. }
            | Self::Autostart { .. }
            | Self::AutoReply { .. }
            | Self::Aliases { .. }
            | Self::Client(_) => Target::default(),
        }
    }
}

// Short-lived: built and consumed once per command.
#[allow(clippy::large_enum_variant)]
pub(super) enum Outcome {
    Reply { kind: EntryKind, text: String, suggestions: Vec<String> },
    Ask { risk: Risk, text: String, action: Pending },
}

/// What applying a confirmed change produced.
pub(super) struct Applied {
    pub(super) kind: EntryKind,
    pub(super) text: String,
    pub(super) client: Option<ClientAction>,
}

/// Sent after a chat command changed the runtime settings, so the Settings
/// page shows the new values.
const RUNTIME_SETTINGS_EVENT: &str = "runtime-settings";
const MAX_LISTED_CHATS: usize = 8;
const MAX_SHOWN_CHARS: usize = 160;

fn text(text: String) -> Outcome {
    Outcome::Reply { kind: EntryKind::Text, text, suggestions: Vec::new() }
}

fn error(text: String) -> Outcome {
    Outcome::Reply { kind: EntryKind::Error, text, suggestions: Vec::new() }
}

fn state(app: &AppHandle) -> tauri::State<'_, Mutex<AppRuntime>> {
    app.state::<Mutex<AppRuntime>>()
}

fn short(value: &str) -> String {
    let value = value.replace('\n', " ");
    if value.chars().count() <= MAX_SHOWN_CHARS {
        return value;
    }
    let cut: String = value.chars().take(MAX_SHOWN_CHARS).collect();
    format!("{cut}…")
}

fn on_off(language: &str, on: bool) -> String {
    if on {
        tr(language, "yoqilgan", "включено", "on")
    } else {
        tr(language, "o'chirilgan", "выключено", "off")
    }
}

fn not_found(language: &str, what: &str) -> Outcome {
    error(format!(
        "{} \"{what}\". {}",
        tr(language, "Topilmadi:", "Не найдено:", "Not found:"),
        tr(
            language,
            "Ro'yxatdagi raqam yoki to'liq nomni yozing.",
            "Напишите номер из списка или полное имя.",
            "Use the number from the list or the full name.",
        )
    ))
}

fn already(language: &str) -> Outcome {
    text(tr(
        language,
        "Bu qiymat allaqachon shunday.",
        "Это значение уже такое.",
        "That is already the value.",
    ))
}

fn stale(language: &str) -> Applied {
    Applied {
        kind: EntryKind::Error,
        text: tr(
            language,
            "Bu qiymat shu orada boshqa joyda o'zgardi, hech narsa o'zgartirilmadi. Buyruqni qayta yozing.",
            "Это значение тем временем изменилось в другом месте; ничего не изменено. Напишите команду ещё раз.",
            "The value changed elsewhere in the meantime; nothing was changed. Type the command again.",
        ),
        client: None,
    }
}

fn saved(language: &str) -> Applied {
    Applied {
        kind: EntryKind::Text,
        text: tr(language, "Saqlandi.", "Сохранено.", "Saved."),
        client: None,
    }
}

fn failed(error: String) -> Applied {
    Applied { kind: EntryKind::Error, text: error, client: None }
}

pub(super) async fn run(app: &AppHandle, name: &str, rest: &str, language: &str) -> Outcome {
    match name {
        "note" => note(app, rest, language).await,
        "answers" => answers(app, rest, language),
        "ai" => ai(app, rest, language).await,
        "settings" => settings(app, rest, language),
        "alias" => alias(app, rest, language).await,
        "send" => send(app, rest, language).await,
        "auto" => auto(app, rest, language).await,
        "tasks" => tasks(app, rest, language).await,
        _ => error("this command is not available".to_owned()),
    }
}

// ---- /note ----

fn note_usage(language: &str) -> Outcome {
    text(tr(
        language,
        "Ishlatish:\n/eslatma @ism — ko'rish\n/eslatma @ism + matn — qo'shish\n/eslatma @ism = matn — almashtirish\n/eslatma @ism - — o'chirish\n/eslatma @ism qoralama — AI chat tarixidan taklif qiladi\n/eslatma @ism murojaat siz | til | munosabat | tug'ilgan 03-15 | lavozim <qiymat> (- tozalaydi)",
        "Как пользоваться:\n/заметка @имя — показать\n/заметка @имя + текст — дописать\n/заметка @имя = текст — заменить\n/заметка @имя - — удалить\n/заметка @имя черновик — AI предложит по истории чата\n/заметка @имя обращение вы | язык | кто | др 03-15 | роль <значение> (- очищает)",
        "Usage:\n/note @name — show\n/note @name + text — append\n/note @name = text — replace\n/note @name - — remove\n/note @name draft — AI suggests one from the chat history\n/note @name address siz | language | relationship | birthday 03-15 | role <value> (- clears)",
    ))
}

/// The chat a note is about.
pub(super) struct NoteTarget {
    account: String,
    chat: String,
    title: String,
}

/// What to change in a note: from a `/note` command or the AI's proposal.
#[derive(Debug, Default)]
pub(super) struct NoteEdit {
    pub(super) append: Option<String>,
    pub(super) replace: Option<String>,
    pub(super) delete: bool,
    pub(super) draft: bool,
    pub(super) fields: Vec<(NoteField, Option<String>)>,
}

impl From<NoteOp> for NoteEdit {
    fn from(op: NoteOp) -> Self {
        match op {
            NoteOp::Show => Self::default(),
            NoteOp::Append(text) => Self { append: Some(text), ..Self::default() },
            NoteOp::Replace(text) => Self { replace: Some(text), ..Self::default() },
            NoteOp::Delete => Self { delete: true, ..Self::default() },
            NoteOp::Draft => Self { draft: true, ..Self::default() },
            NoteOp::Field(field, value) => Self { fields: vec![(field, value)], ..Self::default() },
        }
    }
}

impl NoteEdit {
    fn is_empty(&self) -> bool {
        self.append.is_none()
            && self.replace.is_none()
            && !self.delete
            && !self.draft
            && self.fields.is_empty()
    }

    /// The same change as command text, for one-tap choices.
    fn command_suffix(&self) -> String {
        let mut out = String::new();
        if self.delete {
            return " -".to_owned();
        }
        if self.draft {
            return " draft".to_owned();
        }
        if let Some(text) = &self.replace {
            out = format!(" = {text}");
        } else if let Some(text) = &self.append {
            out = format!(" + {text}");
        } else if let Some((field, value)) = self.fields.first() {
            out = format!(" {} {}", field.key().to_lowercase(), value.as_deref().unwrap_or("-"));
        }
        out
    }
}

/// A chat named in a command.
pub(super) struct FoundChat {
    account: String,
    chat: String,
    title: String,
    kind: ChatKind,
}

/// The chat `name` means: a pick or alias first, then chat titles. Only
/// one-to-one chats, or groups too when `groups` is set. Several matches
/// give a choice built by `suggest(title)`.
async fn find_chat(
    app: &AppHandle,
    name: &str,
    groups: bool,
    suggest: &(dyn Fn(&str) -> String + Sync),
    language: &str,
) -> Result<FoundChat, Box<Outcome>> {
    let Some(account) = ready_account(app) else {
        return Err(Box::new(error(tr(
            language,
            "Telegram ulanmagan.",
            "Telegram не подключён.",
            "Telegram is not connected.",
        ))));
    };
    let chats = match handle(app) {
        Ok(handle) => match handle.list_chats(&account).await {
            Ok(chats) => chats,
            Err(error_value) => {
                return Err(Box::new(error(crate::map_telegram_transport_error(error_value))));
            }
        },
        Err(error_value) => return Err(Box::new(error(error_value))),
    };
    let wanted = |kind: ChatKind| kind == ChatKind::Direct || (groups && kind == ChatKind::Group);
    let listed: Vec<_> = chats.into_iter().filter(|chat| wanted(chat.kind)).collect();
    let titles: Vec<&str> = listed.iter().map(|chat| chat.title.as_str()).collect();
    // A pick or an alias names the chat exactly.
    let known = super::people::known(app);
    let exact_id = known.person(name).or_else(|| groups.then(|| known.group(name)).flatten());
    let exact = exact_id.and_then(|(id, _)| {
        listed.iter().position(|chat| chat.remote_chat_id.as_str() == id.to_string())
    });
    let found = exact.map_or_else(|| match_titles(&titles, name), |at| vec![at]);
    let chat = match found.as_slice() {
        [] => {
            let text = if groups {
                tr(
                    language,
                    "Bunday nomli chat yoki guruh topilmadi:",
                    "Чат или группа с таким именем не найдены:",
                    "No chat or group found named",
                )
            } else {
                tr(
                    language,
                    "Bunday nomli shaxsiy chat topilmadi:",
                    "Личный чат с таким именем не найден:",
                    "No one-to-one chat found named",
                )
            };
            return Err(Box::new(error(format!("{text} \"{name}\"."))));
        }
        [only] => &listed[*only],
        many => {
            let names: Vec<&str> =
                many.iter().take(MAX_LISTED_CHATS).map(|index| titles[*index]).collect();
            let suggestions = names
                .iter()
                .filter(|title| !title.contains(':'))
                .map(|title| suggest(title))
                .collect();
            return Err(Box::new(Outcome::Reply {
                kind: EntryKind::Question,
                text: format!(
                    "{}\n{}",
                    tr(
                        language,
                        "Bir nechta chat mos keldi, qaysi biri? (@ bilan aniq tanlash mumkin)",
                        "Подходит несколько чатов, какой? (можно выбрать точно через @)",
                        "Several chats match. Which one? (you can pick exactly with @)",
                    ),
                    names.join("\n")
                ),
                suggestions,
            }));
        }
    };
    Ok(FoundChat {
        account: account.as_str().to_owned(),
        chat: chat.remote_chat_id.as_str().to_owned(),
        title: chat.title.as_str().to_owned(),
        kind: chat.kind,
    })
}

/// The one-to-one chat `name` means: a pick or alias first, then chat titles.
pub(super) async fn note_target(
    app: &AppHandle,
    name: &str,
    edit: &NoteEdit,
    language: &str,
) -> Result<NoteTarget, Box<Outcome>> {
    let suffix = edit.command_suffix();
    let suggest = move |title: &str| format!("/note {title}{suffix}");
    let found = find_chat(app, name, false, &suggest, language).await?;
    Ok(NoteTarget { account: found.account, chat: found.chat, title: found.title })
}

const MAX_SHOWN_NOTE_CHARS: usize = 600;

fn shown_note(note: &ChatNote, language: &str) -> String {
    if note.is_empty() {
        return tr(language, "(bo'sh)", "(пусто)", "(empty)");
    }
    let text = note.display(language);
    if text.chars().count() <= MAX_SHOWN_NOTE_CHARS {
        return text;
    }
    format!("{}…", text.chars().take(MAX_SHOWN_NOTE_CHARS).collect::<String>())
}

/// Reads the note, applies `edit` and shows before → after for [Save].
pub(super) async fn note_change(
    app: &AppHandle,
    target: NoteTarget,
    edit: NoteEdit,
    language: &str,
) -> Outcome {
    let NoteTarget { account, chat, title } = target;
    let stored_before =
        match crate::get_telegram_chat_ai_note(state(app), account.clone(), chat.clone()).await {
            Ok(note) => note,
            Err(error_value) => return error(error_value),
        };
    let before = ChatNote::parse(&stored_before);
    if edit.is_empty() {
        return text(format!(
            "{} {title}:\n{}",
            tr(language, "Eslatma —", "Заметка —", "Note about"),
            shown_note(&before, language)
        ));
    }
    let mut after = before.clone();
    if edit.delete {
        after = ChatNote::default();
    }
    if edit.draft {
        // The existing ADR-0034 draft: reads the chat's recent history
        // (global AI access required); nothing is saved here.
        match crate::draft_telegram_chat_ai_note(
            app.clone(),
            state(app),
            account.clone(),
            chat.clone(),
            Some(before.text.clone()),
        )
        .await
        {
            Ok(drafted) => after.text = drafted.trim().to_owned(),
            Err(error_value) => return error(error_value),
        }
    }
    if let Some(text_value) = &edit.replace {
        after.text = text_value.trim().to_owned();
    }
    if let Some(text_value) = &edit.append {
        after.append(text_value);
    }
    for (field, value) in &edit.fields {
        after.set_field(*field, value.clone());
    }
    if let Err(error_value) = after.validate() {
        return error(error_value);
    }
    let stored_after = after.format();
    if stored_after == stored_before {
        return already(language);
    }
    let mut message = format!(
        "{} {title}?\n\n{}:\n{}\n\n{}:\n{}",
        tr(language, "Eslatma saqlansinmi —", "Сохранить заметку —", "Save the note about"),
        tr(language, "Oldin", "Было", "Before"),
        shown_note(&before, language),
        tr(language, "Keyin", "Станет", "After"),
        shown_note(&after, language),
    );
    if crate::chat_note::looks_sensitive(&after.format()) {
        message.push_str("\n\n⚠ ");
        message.push_str(&tr(
            language,
            "Eslatmada shaxsiy maxfiy ma'lumot (sog'liq, din, siyosat, moliya va h.k.) bo'lishi mumkin. Eslatma bu chatdagi har bir avto-javob bilan AI provayderga yuboriladi.",
            "В заметке, похоже, есть чувствительные данные (здоровье, религия, политика, финансы и т. п.). Заметка отправляется AI-провайдеру с каждым автоответом в этом чате.",
            "The note seems to contain sensitive details (health, religion, politics, finances, etc.). The note is sent to the AI provider with every automatic reply in this chat.",
        ));
    }
    Outcome::Ask {
        risk: Risk::Reversible,
        text: message,
        action: Pending::Note { account, chat, title, before: stored_before, after: stored_after },
    }
}

/// The AI's proposal (ADR-0039 amendment 1, B): the same card as `/note`.
pub(super) async fn propose_note(
    app: &AppHandle,
    proposal: super::plan::NoteProposal,
    language: &str,
) -> Outcome {
    let given = |value: Option<String>| value.filter(|text| !text.trim().is_empty());
    let mut edit = NoteEdit { append: given(proposal.add), ..NoteEdit::default() };
    for (field, value) in [
        (NoteField::Address, proposal.address),
        (NoteField::Language, proposal.language),
        (NoteField::Relationship, proposal.relationship),
        (NoteField::Birthday, proposal.birthday),
        (NoteField::Role, proposal.role),
    ] {
        if let Some(value) = given(value) {
            edit.fields.push((field, Some(value)));
        }
    }
    match note_target(app, &proposal.person, &edit, language).await {
        Ok(target) => note_change(app, target, edit, language).await,
        Err(outcome) => *outcome,
    }
}

async fn note(app: &AppHandle, rest: &str, language: &str) -> Outcome {
    let Some((name, op)) = parse_note(rest) else {
        return note_usage(language);
    };
    let edit = NoteEdit::from(op);
    match note_target(app, &name, &edit, language).await {
        Ok(target) => note_change(app, target, edit, language).await,
        Err(outcome) => *outcome,
    }
}

// ---- /alias ----

fn alias_usage(language: &str) -> Outcome {
    text(tr(
        language,
        "Ishlatish:\n/taxallus — ro'yxat\n/taxallus boss = @Sardor — qo'shish yoki almashtirish\n/taxallus boss - — o'chirish\nShundan keyin \"boss\" deb yozsangiz, aynan shu odam tushuniladi.",
        "Как пользоваться:\n/псевдоним — список\n/псевдоним босс = @Sardor — добавить или заменить\n/псевдоним босс - — удалить\nПосле этого «босс» всегда означает этого человека.",
        "Usage:\n/alias — the list\n/alias boss = @Sardor — add or replace\n/alias boss - — remove\nAfter that, \"boss\" always means this person.",
    ))
}

async fn alias(app: &AppHandle, rest: &str, language: &str) -> Outcome {
    let memory = super::people::memory(app);
    let group_mark = |group: bool| {
        if group { tr(language, " (guruh)", " (группа)", " (group)") } else { String::new() }
    };
    match parse_alias(rest) {
        AliasOp::List => {
            if memory.aliases.is_empty() {
                return text(tr(
                    language,
                    "Taxalluslar yo'q. Masalan: /taxallus boss = @Sardor",
                    "Псевдонимов нет. Например: /псевдоним босс = @Sardor",
                    "No aliases yet. For example: /alias boss = @Sardor",
                ));
            }
            let mut out = tr(language, "Taxalluslar:", "Псевдонимы:", "Aliases:");
            for alias in &memory.aliases {
                out.push_str(&format!(
                    "\n{} → {}{}",
                    alias.name,
                    alias.title,
                    group_mark(alias.group)
                ));
            }
            text(out)
        }
        AliasOp::Remove(name) => {
            let Some(existing) = memory.alias(&name).cloned() else {
                return not_found(language, &name);
            };
            Outcome::Ask {
                risk: Risk::Reversible,
                text: format!(
                    "{} {} → {}{}?",
                    tr(
                        language,
                        "Taxallus o'chirilsinmi:",
                        "Удалить псевдоним",
                        "Remove the alias"
                    ),
                    existing.name,
                    existing.title,
                    group_mark(existing.group)
                ),
                action: Pending::Aliases {
                    before: memory.aliases.clone(),
                    after: memory.without_alias(&name),
                },
            }
        }
        AliasOp::Set { name, target } => {
            let known = super::people::known(app);
            let resolved = if let Some((id, title)) = known.person(&target) {
                vec![(id, title, false)]
            } else if let Some((id, title)) = known.group(&target) {
                vec![(id, title, true)]
            } else {
                let Some(account) = ready_account(app) else {
                    return error(tr(
                        language,
                        "Telegram ulanmagan.",
                        "Telegram не подключён.",
                        "Telegram is not connected.",
                    ));
                };
                let people = super::find_people(app, &account, &target).await.unwrap_or_default();
                let groups =
                    super::find_groups(app, &account, Some(&target)).await.unwrap_or_default();
                people
                    .into_iter()
                    .map(|c| (c.id, c.name, false))
                    .chain(groups.into_iter().map(|c| (c.id, c.name, true)))
                    .collect()
            };
            let (id, title, group) = match resolved.as_slice() {
                [] => return not_found(language, &target),
                [only] => only.clone(),
                many => {
                    let names: Vec<String> = many
                        .iter()
                        .take(MAX_LISTED_CHATS)
                        .map(|(_, title, group)| format!("{title}{}", group_mark(*group)))
                        .collect();
                    return Outcome::Reply {
                        kind: EntryKind::Question,
                        text: format!(
                            "{}\n{}",
                            tr(
                                language,
                                "Bir nechtasi mos keldi. @ yozib aniq tanlang va buyruqni qayta yuboring:",
                                "Подходит несколько. Напишите @, выберите точно и отправьте команду снова:",
                                "Several match. Type @, pick the exact one and send the command again:",
                            ),
                            names.join("\n")
                        ),
                        suggestions: Vec::new(),
                    };
                }
            };
            let after = match memory.with_alias(Alias {
                name: name.clone(),
                id,
                title: title.clone(),
                group,
            }) {
                Ok(after) => after,
                Err(error_value) => return error(error_value),
            };
            let previous = memory
                .alias(&name)
                .map(|old| format!("{}{} → ", old.title, group_mark(old.group)))
                .unwrap_or_default();
            Outcome::Ask {
                risk: Risk::Reversible,
                text: format!(
                    "{} \"{name}\": {previous}{title}{}",
                    tr(language, "Taxallus", "Псевдоним", "Alias"),
                    group_mark(group)
                ),
                action: Pending::Aliases { before: memory.aliases.clone(), after },
            }
        }
        AliasOp::Bad => alias_usage(language),
    }
}

// ---- /answers ----

fn answers_usage(language: &str) -> Outcome {
    text(tr(
        language,
        "Ishlatish:\n/javoblar — ro'yxat\n/javoblar qo'sh <savol> = <javob>\n/javoblar o'chir <raqam>",
        "Как пользоваться:\n/ответы — список\n/ответы добавить <вопрос> = <ответ>\n/ответы удалить <номер>",
        "Usage:\n/answers — the list\n/answers add <question> = <answer>\n/answers remove <number>",
    ))
}

fn answers(app: &AppHandle, rest: &str, language: &str) -> Outcome {
    let current = match crate::get_ai_answers(state(app)) {
        Ok(entries) => entries,
        Err(error_value) => return error(error_value),
    };
    let count = current.len();
    match parse_answers(rest) {
        AnswersOp::List => {
            if current.is_empty() {
                return text(tr(
                    language,
                    "Javoblar ro'yxati bo'sh. Qo'shish: /javoblar qo'sh <savol> = <javob>",
                    "Список ответов пуст. Добавить: /ответы добавить <вопрос> = <ответ>",
                    "The answer list is empty. Add one: /answers add <question> = <answer>",
                ));
            }
            let mut out = format!(
                "{} ({count}):",
                tr(language, "Javoblar ro'yxati", "Список ответов", "Answer list")
            );
            for (index, entry) in current.iter().enumerate() {
                out.push_str(&format!(
                    "\n{}. {} → {}",
                    index + 1,
                    short(&entry.question),
                    short(&entry.answer)
                ));
            }
            text(out)
        }
        AnswersOp::Add { question, answer } => {
            let mut after = current.clone();
            after.push(AnswerEntry { question: question.clone(), answer: answer.clone() });
            let after = match crate::ai_answers::validate_answers(after) {
                Ok(after) => after,
                Err(error_value) => return error(error_value),
            };
            Outcome::Ask {
                risk: Risk::Reversible,
                text: format!(
                    "{}\n{}: {}\n{}: {}\n{}: {count} → {}",
                    tr(
                        language,
                        "Javoblar ro'yxatiga qo'shilsinmi?",
                        "Добавить в список ответов?",
                        "Add to the answer list?"
                    ),
                    tr(language, "Savol", "Вопрос", "Question"),
                    short(&question),
                    tr(language, "Javob", "Ответ", "Answer"),
                    short(&answer),
                    tr(language, "Yozuvlar", "Записей", "Entries"),
                    after.len()
                ),
                action: Pending::Answers { before: current, after },
            }
        }
        AnswersOp::Remove(number) => {
            if number > count {
                return not_found(language, &number.to_string());
            }
            let mut after = current.clone();
            let removed = after.remove(number - 1);
            Outcome::Ask {
                risk: Risk::Reversible,
                text: format!(
                    "{} {number}?\n{} → {}\n{}: {count} → {}",
                    tr(
                        language,
                        "Ro'yxatdan olib tashlansinmi:",
                        "Удалить из списка запись",
                        "Remove entry"
                    ),
                    short(&removed.question),
                    short(&removed.answer),
                    tr(language, "Yozuvlar", "Записей", "Entries"),
                    count - 1
                ),
                action: Pending::Answers { before: current, after },
            }
        }
        AnswersOp::Bad => answers_usage(language),
    }
}

// ---- /ai ----

fn ai_usage(language: &str) -> Outcome {
    text(tr(
        language,
        "Ishlatish:\n/ai — ulanishlar ro'yxati\n/ai sina <raqam yoki nom>\n/ai yoq | o'chir <raqam>\n/ai yuqori | pastga <raqam> — tartib\n/ai sig'im <raqam> <1-8>\nKalit va yangi ulanish faqat \"AI modellari\" sahifasida.",
        "Как пользоваться:\n/ии — список подключений\n/ии тест <номер или имя>\n/ии вкл | выкл <номер>\n/ии вверх | вниз <номер> — порядок\n/ии ёмкость <номер> <1-8>\nКлючи и новые подключения — только на странице «AI-модели».",
        "Usage:\n/ai — list of connections\n/ai test <number or name>\n/ai on | off <number>\n/ai up | down <number> — order\n/ai capacity <number> <1-8>\nKeys and new connections only on the AI Models page.",
    ))
}

fn stored_connection(app: &AppHandle, id: &str) -> Option<AiConnection> {
    let ai = crate::ai_runtime(&state(app)).ok()?;
    let runtime = ai.lock().ok()?;
    runtime.store.connections.iter().find(|connection| connection.id == id).cloned()
}

fn input_from(connection: &AiConnection) -> AiConnectionInput {
    AiConnectionInput {
        label: connection.label.clone(),
        preset_id: connection.preset_id.clone(),
        endpoint: connection.endpoint.clone(),
        model: connection.model.clone(),
        enabled: connection.enabled,
        max_concurrent: connection.max_concurrent,
    }
}

fn health_text(language: &str, view: &crate::ai_connections::AiConnectionView) -> String {
    use crate::ai_connections::AiHealthState as S;
    match view.health.as_ref().map(|health| health.state) {
        None => tr(language, "tekshirilmagan", "не проверено", "not tested"),
        Some(S::Ready) => tr(language, "tayyor", "готово", "ready"),
        Some(S::RateLimited) => tr(language, "limitda", "лимит", "rate limited"),
        Some(S::KeyRejected) => tr(language, "kalit rad etildi", "ключ отклонён", "key rejected"),
        Some(S::Unreachable) => tr(language, "ulanib bo'lmadi", "недоступно", "unreachable"),
        Some(S::Error) => tr(language, "xato", "ошибка", "error"),
    }
}

async fn ai(app: &AppHandle, rest: &str, language: &str) -> Outcome {
    let views = match crate::list_ai_connections(state(app)) {
        Ok(views) => views,
        Err(error_value) => return error(error_value),
    };
    let labels: Vec<&str> = views.iter().map(|view| view.label.as_str()).collect();
    let op = parse_ai(rest);
    let target = match &op {
        AiOp::Test(target)
        | AiOp::Enable(target, _)
        | AiOp::Move(target, _)
        | AiOp::Capacity(target, _) => match pick(&labels, target) {
            Some(index) => Some(index),
            None => return not_found(language, target),
        },
        _ => None,
    };
    match op {
        AiOp::List => {
            if views.is_empty() {
                return text(tr(
                    language,
                    "AI ulanishi yo'q. Uni \"AI modellari\" sahifasida qo'shing.",
                    "Подключений AI нет. Добавьте его на странице «AI-модели».",
                    "There are no AI connections. Add one on the AI Models page.",
                ));
            }
            let mut out = tr(
                language,
                "AI ulanishlari (tartib bo'yicha):",
                "Подключения AI (по порядку):",
                "AI connections (in order):",
            );
            for (index, view) in views.iter().enumerate() {
                out.push_str(&format!(
                    "\n{}. {} ({}) — {} · {} {} · {}",
                    index + 1,
                    view.label,
                    view.model,
                    on_off(language, view.enabled),
                    stored_connection(app, &view.id).map_or(1, |c| c.max_concurrent),
                    tr(language, "parallel", "параллельно", "at once"),
                    health_text(language, view)
                ));
            }
            text(out)
        }
        AiOp::Secret => text(tr(
            language,
            "Kalitlar va yangi ulanishlar faqat himoyalangan formada: \"AI modellari\" sahifasini oching. Kalitni chatga yozmang.",
            "Ключи и новые подключения — только в защищённой форме: откройте страницу «AI-модели». Не пишите ключ в чат.",
            "Keys and new connections use the protected form only: open the AI Models page. Do not type a key in the chat.",
        )),
        AiOp::Bad => ai_usage(language),
        AiOp::Test(_) => {
            let view = &views[target.unwrap_or_default()];
            match crate::test_ai_connection(state(app), view.id.clone()).await {
                Ok(after) => {
                    let tested = after.iter().find(|item| item.id == view.id);
                    text(format!(
                        "{} {}: {}",
                        tr(language, "Sinov", "Проверка", "Test"),
                        view.label,
                        tested.map_or_else(String::new, |item| {
                            let message =
                                item.health.as_ref().map(|h| h.message.clone()).unwrap_or_default();
                            format!("{} {}", health_text(language, item), message).trim().to_owned()
                        })
                    ))
                }
                Err(error_value) => error(error_value),
            }
        }
        AiOp::Enable(_, on) => {
            let view = &views[target.unwrap_or_default()];
            let Some(before) = stored_connection(app, &view.id) else {
                return not_found(language, &view.label);
            };
            if before.enabled == on {
                return already(language);
            }
            let mut after = input_from(&before);
            after.enabled = on;
            Outcome::Ask {
                risk: Risk::Reversible,
                text: format!(
                    "{} {}: {} → {}",
                    tr(language, "AI ulanishi", "Подключение AI", "AI connection"),
                    before.label,
                    on_off(language, before.enabled),
                    on_off(language, on)
                ),
                action: Pending::AiUpdate { before, after },
            }
        }
        AiOp::Capacity(_, count) => {
            let view = &views[target.unwrap_or_default()];
            let Some(before) = stored_connection(app, &view.id) else {
                return not_found(language, &view.label);
            };
            if before.max_concurrent == count {
                return already(language);
            }
            let mut after = input_from(&before);
            after.max_concurrent = count;
            Outcome::Ask {
                risk: Risk::Reversible,
                text: format!(
                    "{} {}: {} → {count}",
                    tr(
                        language,
                        "Bir vaqtdagi so'rovlar —",
                        "Запросов одновременно —",
                        "Requests at once for"
                    ),
                    before.label,
                    before.max_concurrent
                ),
                action: Pending::AiUpdate { before, after },
            }
        }
        AiOp::Move(_, up) => {
            let index = target.unwrap_or_default();
            if (up && index == 0) || (!up && index + 1 == views.len()) {
                return already(language);
            }
            let to = if up { index } else { index + 2 };
            Outcome::Ask {
                risk: Risk::Reversible,
                text: format!(
                    "{} {}: {} → {to}",
                    tr(
                        language,
                        "Tartib o'zgarsinmi —",
                        "Изменить порядок —",
                        "Change the order of"
                    ),
                    views[index].label,
                    index + 1
                ),
                action: Pending::AiMove {
                    order: views.iter().map(|view| view.id.clone()).collect(),
                    id: views[index].id.clone(),
                    up,
                },
            }
        }
    }
}

// ---- /settings ----

fn settings_usage(language: &str) -> String {
    tr(
        language,
        "O'zgartirish:\n/sozlamalar bildirishnoma | tray | avtostart | belgi yoq/o'chir\n/sozlamalar kechikish <soniya>\n/sozlamalar til uz | ru | en\n/sozlamalar mavzu dark | light | mint\n/sozlamalar tugma Ctrl+Space | o'chir",
        "Изменить:\n/настройки уведомления | трей | автозапуск | маркер вкл/выкл\n/настройки задержка <секунды>\n/настройки язык uz | ru | en\n/настройки тема dark | light | mint\n/настройки сочетание Ctrl+Space | выкл",
        "To change:\n/settings notifications | tray | autostart | marker on/off\n/settings delay <seconds>\n/settings language uz | ru | en\n/settings theme dark | light | mint\n/settings shortcut Ctrl+Space | off",
    )
}

fn shortcut_label(language: &str) -> String {
    tr(
        language,
        "Yordamchini ochish tugmasi",
        "Сочетание клавиш для ассистента",
        "Shortcut that opens the assistant",
    )
}

fn auto_reply(app: &AppHandle) -> Result<AutoReplySettings, String> {
    crate::get_telegram_ai_access(state(app)).map(|access| access.auto_reply)
}

fn ask_runtime(
    language: &str,
    label: String,
    before: RuntimeSettings,
    after: RuntimeSettings,
    old: bool,
    new: bool,
) -> Outcome {
    if old == new {
        return already(language);
    }
    Outcome::Ask {
        risk: Risk::Reversible,
        text: format!("{label}: {} → {}", on_off(language, old), on_off(language, new)),
        action: Pending::Runtime { before, after },
    }
}

fn settings(app: &AppHandle, rest: &str, language: &str) -> Outcome {
    let runtime = crate::get_runtime_settings(state(app));
    let notifications = || tr(language, "Bildirishnomalar", "Уведомления", "Notifications");
    let tray = || {
        tr(
            language,
            "Yopilganda trayda qolish",
            "Сворачивать в трей при закрытии",
            "Stay in the tray when closed",
        )
    };
    let autostart = || tr(language, "Avtostart", "Автозапуск", "Autostart");
    let marker = || {
        tr(
            language,
            "\"WALL-E:\" belgisi avto-javoblarda",
            "Метка «WALL-E:» в автоответах",
            "\"WALL-E:\" marker in auto-replies",
        )
    };
    let delay = || tr(language, "Avto-javob kechikishi", "Задержка автоответа", "Auto-reply delay");
    match parse_settings(rest) {
        SettingOp::Show => {
            let mut out = format!(
                "{}: {}\n{}: {}\n{}: {}",
                notifications(),
                on_off(language, runtime.notifications_enabled),
                tray(),
                on_off(language, runtime.close_to_tray),
                autostart(),
                on_off(language, runtime.autostart_enabled)
            );
            if let Ok(auto) = auto_reply(app) {
                out.push_str(&format!(
                    "\n{}: {}\n{}: {} s",
                    marker(),
                    on_off(language, auto.marker),
                    delay(),
                    auto.delay_seconds
                ));
            }
            out.push_str(&format!(
                "\n{}: {}",
                shortcut_label(language),
                if runtime.assistant_shortcut.is_empty() {
                    tr(language, "o'chirilgan", "выключено", "off")
                } else {
                    runtime.assistant_shortcut.clone()
                }
            ));
            out.push_str(&format!(
                "\n{}: {language}\n\n{}",
                tr(language, "Til", "Язык", "Language"),
                settings_usage(language)
            ));
            text(out)
        }
        SettingOp::Notifications(on) => {
            let after = RuntimeSettings { notifications_enabled: on, ..runtime.clone() };
            ask_runtime(
                language,
                notifications(),
                runtime.clone(),
                after,
                runtime.notifications_enabled,
                on,
            )
        }
        SettingOp::Tray(on) => {
            let after = RuntimeSettings { close_to_tray: on, ..runtime.clone() };
            ask_runtime(language, tray(), runtime.clone(), after, runtime.close_to_tray, on)
        }
        SettingOp::Autostart(on) => {
            if runtime.autostart_enabled == on {
                return already(language);
            }
            Outcome::Ask {
                risk: Risk::Reversible,
                text: format!(
                    "{}: {} → {}",
                    autostart(),
                    on_off(language, runtime.autostart_enabled),
                    on_off(language, on)
                ),
                action: Pending::Autostart { before: runtime.autostart_enabled, after: on },
            }
        }
        SettingOp::Marker(on) => {
            let before = match auto_reply(app) {
                Ok(before) => before,
                Err(error_value) => return error(error_value),
            };
            if before.marker == on {
                return already(language);
            }
            let mut text_value = format!(
                "{}: {} → {}",
                marker(),
                on_off(language, before.marker),
                on_off(language, on)
            );
            if !on {
                text_value.push_str(&format!(
                    "\n{}",
                    tr(
                        language,
                        "Odamlar javobni AI yozganini bilmay qoladi.",
                        "Люди не будут знать, что ответ написал AI.",
                        "People will no longer see that AI wrote the reply.",
                    )
                ));
            }
            let after = AutoReplySettings { marker: on, ..before.clone() };
            // Removing the marker changes what other people see.
            Outcome::Ask {
                risk: if on { Risk::Reversible } else { Risk::People },
                text: text_value,
                action: Pending::AutoReply { before, after },
            }
        }
        SettingOp::Delay(seconds) => {
            if !(AUTO_REPLY_MIN_DELAY_SECONDS..=AUTO_REPLY_MAX_DELAY_SECONDS).contains(&seconds) {
                return error(format!(
                    "{} {AUTO_REPLY_MIN_DELAY_SECONDS}–{AUTO_REPLY_MAX_DELAY_SECONDS} s.",
                    tr(
                        language,
                        "Kechikish chegarasi:",
                        "Допустимая задержка:",
                        "The delay must be"
                    ),
                ));
            }
            let before = match auto_reply(app) {
                Ok(before) => before,
                Err(error_value) => return error(error_value),
            };
            if before.delay_seconds == seconds {
                return already(language);
            }
            let after = AutoReplySettings { delay_seconds: seconds, ..before.clone() };
            Outcome::Ask {
                risk: Risk::Reversible,
                text: format!("{}: {} s → {seconds} s", delay(), before.delay_seconds),
                action: Pending::AutoReply { before, after },
            }
        }
        SettingOp::Language(value) => {
            if value == language {
                return already(language);
            }
            Outcome::Ask {
                risk: Risk::Reversible,
                text: format!("{}: {language} → {value}", tr(language, "Til", "Язык", "Language")),
                action: Pending::Client(ClientAction { kind: "language", value }),
            }
        }
        SettingOp::Theme(value) => Outcome::Ask {
            risk: Risk::Reversible,
            text: format!("{}: → {value}", tr(language, "Mavzu", "Тема", "Theme")),
            action: Pending::Client(ClientAction { kind: "theme", value }),
        },
        SettingOp::Shortcut(wanted) => {
            if let Err(error_value) = crate::validate_shortcut(&wanted) {
                return error(error_value);
            }
            if wanted == runtime.assistant_shortcut {
                return already(language);
            }
            let off = || tr(language, "o'chirilgan", "выключено", "off");
            let shown = |value: &str| if value.is_empty() { off() } else { value.to_owned() };
            let after = RuntimeSettings { assistant_shortcut: wanted.clone(), ..runtime.clone() };
            Outcome::Ask {
                risk: Risk::Reversible,
                text: format!(
                    "{}: {} → {}",
                    shortcut_label(language),
                    shown(&runtime.assistant_shortcut),
                    shown(&wanted)
                ),
                action: Pending::Runtime { before: runtime, after },
            }
        }
        SettingOp::RateLimits => text(tr(
            language,
            "Umumiy yuborish limitlari xavfsizlik uchun belgilangan va o'zgartirilmaydi.",
            "Общие лимиты отправки заданы для безопасности и не меняются.",
            "The shared sending limits are fixed for safety and cannot be changed.",
        )),
        SettingOp::Bad => text(settings_usage(language)),
    }
}

// ---- /send (ADR-0039 amendment 1, A) ----

fn send_usage(language: &str) -> Outcome {
    text(tr(
        language,
        "Ishlatish:\n/yubor @ism matn\n/yubor Ism Familiya: matn\n/yubor @ism \"matn\"\nMatn aynan shunday, \"WALL-E:\" belgisiz yuboriladi. Bir buyruq — bitta chat; bir nechta odamga /vazifa.",
        "Как пользоваться:\n/отправить @имя текст\n/отправить Имя Фамилия: текст\n/отправить @имя \"текст\"\nТекст уходит как есть, без пометки \"WALL-E:\". Одна команда — один чат; нескольким людям — /задача.",
        "Usage:\n/send @name text\n/send First Last: text\n/send @name \"text\"\nThe text is sent exactly as written, without \"WALL-E:\". One command, one chat; for several people use /task.",
    ))
}

fn is_time(phrase: &str) -> bool {
    let now = OffsetDateTime::now_utc();
    super::when::parse_when(phrase, PrimitiveDateTime::new(now.date(), now.time())).is_some()
}

async fn send(app: &AppHandle, rest: &str, language: &str) -> Outcome {
    let Some(op) = parse_send(rest) else { return send_usage(language) };
    let message = if op.when.is_empty() {
        op.text
    } else if is_time(&op.when) {
        return error(tr(
            language,
            "Keyinroq yuborish hali chatdan ishlamaydi. Hozir yuborish uchun vaqtni olib tashlang yoki vaqtli xabar uchun /vazifa yozing.",
            "Отложенная отправка из чата пока не работает. Уберите время, чтобы отправить сейчас, или используйте /задача.",
            "Sending later is not available from chat yet. Remove the time to send now, or use /task for a timed message.",
        ));
    } else {
        op.whole
    };
    if let Err(reason) = outgoing::check_text(&message) {
        return error(reason.to_owned());
    }
    if outgoing::blocked(app).is_some() {
        return error(tr(
            language,
            "Avtomatlashtirish pauzada yoki to'xtatilgan, hech narsa yuborilmaydi. Davom ettirish: /davom",
            "Автоматизация на паузе или остановлена, ничего не отправляется. Продолжить: /продолжить",
            "Automation is paused or stopped, so nothing is sent. To continue: /resume",
        ));
    }
    send_card(app, &op.name, message, false, language).await
}

/// A message the AI wrote because the owner asked to write to someone now
/// (ADR-0039 amendment 1 A, ADR-0043). The same checks and confirmation as
/// `/send`; the text gets the "WALL-E:" marker when that setting is on.
pub(super) async fn propose_send(
    app: &AppHandle,
    proposal: super::plan::SendProposal,
    language: &str,
) -> Outcome {
    let marker = auto_reply(app).map_or(true, |settings| settings.marker);
    let Some(message) = crate::telegram_auto_reply::prepare_reply_text(&proposal.text, marker)
    else {
        return error(tr(
            language,
            "AI bo'sh matn yozdi, hech narsa yuborilmadi. Qaytadan ayting.",
            "AI написал пустой текст, ничего не отправлено. Скажите ещё раз.",
            "The AI wrote an empty text, so nothing was sent. Please say it again.",
        ));
    };
    if let Err(reason) = outgoing::check_text(&message) {
        return error(reason.to_owned());
    }
    if outgoing::blocked(app).is_some() {
        return error(tr(
            language,
            "Avtomatlashtirish pauzada yoki to'xtatilgan, hech narsa yuborilmaydi. Davom ettirish: /davom",
            "Автоматизация на паузе или остановлена, ничего не отправляется. Продолжить: /продолжить",
            "Automation is paused or stopped, so nothing is sent. To continue: /resume",
        ));
    }
    send_card(app, proposal.person.trim(), message, true, language).await
}

/// The confirmation card of one message to one chat.
async fn send_card(
    app: &AppHandle,
    name: &str,
    message: String,
    ai_written: bool,
    language: &str,
) -> Outcome {
    let suggest = |title: &str| format!("/send {title}: {message}");
    let chat = match find_chat(app, name, true, &suggest, language).await {
        Ok(chat) => chat,
        Err(outcome) => return *outcome,
    };
    let group = chat.kind == ChatKind::Group;
    let mut card = format!(
        "{}\n\n{}: {}{}\n{}:\n{}\n\n{}",
        tr(language, "Xabar yuborilsinmi?", "Отправить сообщение?", "Send this message?"),
        tr(language, "Kimga", "Кому", "To"),
        chat.title,
        if group {
            tr(language, "  [GURUH]", "  [ГРУППА]", "  [GROUP]")
        } else {
            String::new()
        },
        if ai_written {
            tr(
                language,
                "Matn (AI yozdi; aynan shu yuboriladi)",
                "Текст (написал AI; отправится именно он)",
                "Text (written by the AI; exactly this is sent)",
            )
        } else {
            tr(
                language,
                "Matn (aynan shunday, \"WALL-E:\" belgisiz)",
                "Текст (как есть, без пометки \"WALL-E:\")",
                "Text (exactly as written, without \"WALL-E:\")",
            )
        },
        message,
        tr(
            language,
            "Tasdiqlagandan keyin xabar 10 soniya ushlab turiladi — shu vaqtda bekor qilish mumkin. Avtomatlashtirish ruxsati va umumiy tezlik chegaralari amal qiladi.",
            "После подтверждения сообщение ждёт 10 секунд — в это время его можно отменить. Действуют разрешение автоматизации и общие лимиты.",
            "After you confirm, the message waits 10 seconds and can be cancelled meanwhile. The automation gate and the shared rate limits apply.",
        ),
    );
    if group {
        card.push_str("\n⚠ ");
        card.push_str(&tr(
            language,
            "Bu guruh: xabarni guruhdagi hamma ko'radi.",
            "Это группа: сообщение увидят все участники.",
            "This is a group: everyone in it will see the message.",
        ));
    }
    Outcome::Ask {
        risk: Risk::People,
        text: card,
        action: Pending::Send(SendDraft {
            account: chat.account,
            chat: chat.chat,
            title: chat.title,
            group,
            text: message,
        }),
    }
}

// ---- /auto ----

fn auto_usage(language: &str) -> Outcome {
    text(tr(
        language,
        "Ishlatish:\n/avto — holat\n/avto @ism — chat rejimi\n/avto @ism o'chiq | taklif | avto\n/avto javoblar yoq | o'chir — avto-javoblar\n/avto hammaga yoq | o'chir — rejimi tanlanmagan shaxsiy chatlarga ham javob",
        "Как пользоваться:\n/авто — состояние\n/авто @имя — режим чата\n/авто @имя выкл | подсказка | авто\n/авто автоответы вкл | выкл\n/авто всем вкл | выкл — отвечать и в личных чатах без выбранного режима",
        "Usage:\n/auto — state\n/auto @name — chat mode\n/auto @name off | suggest | auto\n/auto replies on | off\n/auto everyone on | off — also reply in one-to-one chats with no chosen mode",
    ))
}

fn mode_of(access: &TelegramAiAccess, account: &str, chat: &str) -> Option<TelegramChatAiMode> {
    let key = TelegramAiAccess::chat_key(account, chat);
    if access.auto_chats.contains(&key) {
        Some(TelegramChatAiMode::Auto)
    } else if access.chats.contains(&key) {
        Some(TelegramChatAiMode::Suggest)
    } else if access.off_chats.contains(&key) {
        Some(TelegramChatAiMode::Off)
    } else {
        None
    }
}

fn mode_text(language: &str, mode: Option<TelegramChatAiMode>) -> String {
    match mode {
        Some(TelegramChatAiMode::Off) => tr(language, "o'chiq", "выкл", "off"),
        Some(TelegramChatAiMode::Suggest) => tr(language, "taklif", "подсказка", "suggest"),
        Some(TelegramChatAiMode::Auto) => tr(language, "avto", "авто", "auto"),
        None => tr(language, "tanlanmagan", "не выбран", "not chosen"),
    }
}

fn access(app: &AppHandle) -> Result<TelegramAiAccess, String> {
    crate::get_telegram_ai_access(state(app))
}

fn auto_switch(
    language: &str,
    before: AutoReplySettings,
    after: AutoReplySettings,
    label: String,
    old: bool,
    new: bool,
    widening: String,
) -> Outcome {
    if old == new {
        return already(language);
    }
    let mut message = format!("{label}: {} → {}", on_off(language, old), on_off(language, new));
    if new {
        message.push_str("\n\n");
        message.push_str(&widening);
    }
    Outcome::Ask {
        // Turning on can message more people; turning off only narrows.
        risk: if new { Risk::People } else { Risk::Reversible },
        text: message,
        action: Pending::AutoReply { before, after },
    }
}

async fn auto(app: &AppHandle, rest: &str, language: &str) -> Outcome {
    let current = match access(app) {
        Ok(access) => access,
        Err(error_value) => return error(error_value),
    };
    match parse_auto(rest) {
        AutoOp::Show => {
            let count = current.auto_chats.len();
            text(format!(
                "{}: {}\n{}: {}\n{}: {}\n{}: {count}",
                tr(language, "Global AI ruxsati", "Общий доступ AI", "Global AI access"),
                on_off(language, current.enabled),
                tr(language, "Avto-javoblar", "Автоответы", "Automatic replies"),
                on_off(language, current.auto_reply.enabled),
                tr(language, "Hammaga javob", "Отвечать всем", "Reply to everyone"),
                on_off(language, current.auto_reply.everyone),
                tr(language, "Avto rejimidagi chatlar", "Чатов в режиме авто", "Chats set to auto"),
            ))
        }
        AutoOp::Chat(name) => {
            let suggest = |title: &str| format!("/auto {title}");
            match find_chat(app, &name, true, &suggest, language).await {
                Ok(chat) => text(format!(
                    "{}: {}",
                    chat.title,
                    mode_text(language, mode_of(&current, &chat.account, &chat.chat))
                )),
                Err(outcome) => *outcome,
            }
        }
        AutoOp::SetChat(name, word) => {
            let after = match word {
                ChatModeWord::Off => TelegramChatAiMode::Off,
                ChatModeWord::Suggest => TelegramChatAiMode::Suggest,
                ChatModeWord::Auto => TelegramChatAiMode::Auto,
            };
            let suffix = mode_text(language, Some(after));
            let suggest = move |title: &str| format!("/auto {title} {suffix}");
            let chat = match find_chat(app, &name, true, &suggest, language).await {
                Ok(chat) => chat,
                Err(outcome) => return *outcome,
            };
            let before = mode_of(&current, &chat.account, &chat.chat);
            if before == Some(after) {
                return already(language);
            }
            let group = chat.kind == ChatKind::Group;
            let effect = match (after, group) {
                (TelegramChatAiMode::Off, _) => tr(
                    language,
                    "AI bu chatni o'qimaydi va javob yozmaydi.",
                    "AI не читает этот чат и не отвечает в нём.",
                    "AI does not read this chat or reply in it.",
                ),
                (TelegramChatAiMode::Suggest, _) => tr(
                    language,
                    "AI bu chatni o'qiydi va javob taklif qiladi, o'zi hech narsa yubormaydi.",
                    "AI читает этот чат и предлагает ответы, но сам ничего не отправляет.",
                    "AI reads this chat and suggests replies; it sends nothing itself.",
                ),
                (TelegramChatAiMode::Auto, false) => tr(
                    language,
                    "AI bu chatdagi yangi xabarlarga o'zi javob yozadi: avto-javoblar yoqilgan, avtomatlashtirish ochiq va tezlik chegaralari doirasida.",
                    "AI сам отвечает на новые сообщения в этом чате: при включённых автоответах, открытой автоматизации и в пределах лимитов.",
                    "AI replies to new messages in this chat on its own, while automatic replies are on, automation is open and within the rate limits.",
                ),
                (TelegramChatAiMode::Auto, true) => tr(
                    language,
                    "AI bu guruhda faqat sizni eslatgan yoki sizga javob bergan xabarlarga o'zi javob yozadi. Siz egasi yoki admin ekaningiz har javobdan oldin tekshiriladi.",
                    "AI сам отвечает в этой группе только на сообщения, где вас упомянули или ответили вам. Что вы владелец или администратор, проверяется перед каждым ответом.",
                    "AI replies in this group only to messages that mention you or reply to you. That you own or administer it is checked before every reply.",
                ),
            };
            let mut message = format!(
                "{} — {}?\n{} → {}\n\n{effect}",
                chat.title,
                tr(language, "AI rejimi o'zgarsinmi", "изменить режим AI", "change the AI mode"),
                mode_text(language, before),
                mode_text(language, Some(after)),
            );
            if after != TelegramChatAiMode::Off && !current.enabled {
                message.push_str("\n⚠ ");
                message.push_str(&tr(
                    language,
                    "Global AI ruxsati o'chiq: AI sahifasida yoqmaguningizcha rejim ishlamaydi.",
                    "Общий доступ AI выключен: режим не работает, пока его не включить на странице AI.",
                    "Global AI access is off: the mode has no effect until you turn it on on the AI page.",
                ));
            }
            if after == TelegramChatAiMode::Auto && !current.auto_reply.enabled {
                message.push_str("\n⚠ ");
                message.push_str(&tr(
                    language,
                    "Avto-javoblar o'chiq: /avto javoblar yoq",
                    "Автоответы выключены: /авто автоответы вкл",
                    "Automatic replies are off: /auto replies on",
                ));
            }
            Outcome::Ask {
                risk: if after == TelegramChatAiMode::Off {
                    Risk::Reversible
                } else {
                    Risk::People
                },
                text: message,
                action: Pending::ChatMode { account: chat.account, chat: chat.chat, before, after },
            }
        }
        AutoOp::Everyone(on) => {
            let before = current.auto_reply.clone();
            let after = AutoReplySettings { everyone: on, ..before.clone() };
            auto_switch(
                language,
                before,
                after,
                tr(language, "Hammaga javob", "Отвечать всем", "Reply to everyone"),
                current.auto_reply.everyone,
                on,
                tr(
                    language,
                    "AI rejimi tanlanmagan shaxsiy chatlarda ham odamlarga avto-javob yoziladi (botlar, kanallar, guruhlar va Telegram xizmat chatlari hech qachon). \"O'chiq\" va \"Taklif\" chatlari o'zgarmaydi.",
                    "Автоответы пойдут и в личные чаты без выбранного режима (никогда — ботам, каналам, группам и служебным чатам Telegram). Чаты «выкл» и «подсказка» не меняются.",
                    "Automatic replies also go to one-to-one chats with no chosen mode (never to bots, channels, groups or Telegram service chats). Chats set to Off or Suggest are not affected.",
                ),
            )
        }
        AutoOp::Replies(on) => {
            let before = current.auto_reply.clone();
            let after = AutoReplySettings { enabled: on, ..before.clone() };
            auto_switch(
                language,
                before,
                after,
                tr(language, "Avto-javoblar", "Автоответы", "Automatic replies"),
                current.auto_reply.enabled,
                on,
                format!(
                    "{} {}",
                    tr(
                        language,
                        "\"Avto\" rejimidagi chatlarda AI o'zi javob yoza boshlaydi. Bunday chatlar:",
                        "В чатах в режиме «авто» AI начнёт отвечать сам. Таких чатов:",
                        "AI starts replying on its own in chats set to Auto. Such chats:",
                    ),
                    current.auto_chats.len()
                ),
            )
        }
        AutoOp::Bad => auto_usage(language),
    }
}

// ---- /tasks actions ----

/// The order of `/tasks`, so numbers in the list pick the same task.
pub(super) fn sort_tasks(tasks: &mut [ScheduledTask]) {
    tasks.sort_by_cached_key(|task| task.name.to_lowercase());
}

async fn sorted_tasks(app: &AppHandle) -> Result<Vec<ScheduledTask>, String> {
    let mut tasks = crate::task_repository(&state(app))?
        .list_tasks()
        .await
        .map_err(|_| "tasks could not be read".to_owned())?;
    sort_tasks(&mut tasks);
    Ok(tasks)
}

fn tasks_usage(language: &str) -> Outcome {
    text(tr(
        language,
        "Ishlatish:\n/vazifalar — ro'yxat\n/vazifalar yoq <raqam yoki nom>\n/vazifalar o'chir <raqam yoki nom>\n/vazifalar ishga <raqam yoki nom> — hozir ishga tushirish\n/vazifalar yo'qot <raqam yoki nom> — butunlay o'chirish",
        "Как пользоваться:\n/задачи — список\n/задачи вкл <номер или имя>\n/задачи выкл <номер или имя>\n/задачи запустить <номер или имя> — выполнить сейчас\n/задачи удалить <номер или имя> — удалить совсем",
        "Usage:\n/tasks — list\n/tasks on <number or name>\n/tasks off <number or name>\n/tasks run <number or name> — run now\n/tasks delete <number or name> — delete for good",
    ))
}

fn state_text(language: &str, task_state: ScheduledTaskState) -> String {
    match task_state {
        ScheduledTaskState::Enabled => tr(language, "yoqilgan", "включена", "enabled"),
        ScheduledTaskState::Disabled => tr(language, "o'chirilgan", "выключена", "disabled"),
        ScheduledTaskState::Cancelled => tr(language, "bekor qilingan", "отменена", "cancelled"),
    }
}

async fn tasks(app: &AppHandle, rest: &str, language: &str) -> Outcome {
    let op = parse_tasks(rest);
    let target = match &op {
        TasksOp::Enable(target)
        | TasksOp::Disable(target)
        | TasksOp::Run(target)
        | TasksOp::Delete(target) => target.clone(),
        TasksOp::List | TasksOp::Bad => return tasks_usage(language),
    };
    let tasks = match sorted_tasks(app).await {
        Ok(tasks) => tasks,
        Err(error_value) => return error(error_value),
    };
    let names: Vec<&str> = tasks.iter().map(|task| task.name.as_str()).collect();
    let Some(index) = pick(&names, &target) else { return not_found(language, &target) };
    let task = &tasks[index];
    let id = task.id.clone();
    let updated_at = task.updated_at.as_str().to_owned();
    let name = &task.name;
    let set_state = |after: ScheduledTaskState, risk: Risk, note: String| {
        if task.state == after {
            return already(language);
        }
        Outcome::Ask {
            risk,
            text: format!(
                "«{name}»: {} → {}{note}",
                state_text(language, task.state),
                state_text(language, after)
            ),
            action: Pending::TaskState { id: id.clone(), updated_at: updated_at.clone(), after },
        }
    };
    match op {
        TasksOp::Enable(_) => set_state(
            ScheduledTaskState::Enabled,
            Risk::People,
            format!(
                "\n\n{}",
                tr(
                    language,
                    "Yoqilgan vazifa o'z vaqtida odamlarga xabar yuborishi mumkin.",
                    "Включённая задача может отправлять сообщения людям по расписанию.",
                    "An enabled task may send messages to people on schedule.",
                )
            ),
        ),
        TasksOp::Disable(_) => {
            set_state(ScheduledTaskState::Disabled, Risk::Reversible, String::new())
        }
        TasksOp::Run(_) => Outcome::Ask {
            risk: Risk::People,
            text: format!(
                "«{name}» — {}\n\n{}",
                tr(language, "hozir ishga tushirilsinmi?", "запустить сейчас?", "run it now?"),
                tr(
                    language,
                    "Vazifa hozir bajariladi va odamlarga xabar yuborishi mumkin. Avtomatlashtirish ruxsati va tezlik chegaralari amal qiladi.",
                    "Задача выполнится сейчас и может отправить сообщения людям. Действуют разрешение автоматизации и лимиты.",
                    "The task runs now and may send messages to people. The automation gate and rate limits apply.",
                )
            ),
            action: Pending::TaskRun { id, updated_at },
        },
        TasksOp::Delete(_) => Outcome::Ask {
            risk: Risk::Destructive,
            text: format!(
                "«{name}» — {}\n\n{}",
                tr(language, "butunlay o'chirilsinmi?", "удалить совсем?", "delete it for good?"),
                tr(
                    language,
                    "Vazifa, uning ishga tushish tarixi va tekshiruv natijalari o'chiriladi. Buni qaytarib bo'lmaydi. Qizil tugma 3 soniyadan keyin ishlaydi.",
                    "Будут удалены задача, история её запусков и результаты проверок. Это нельзя отменить. Красная кнопка заработает через 3 секунды.",
                    "The task, its run history and check-in results are deleted. This cannot be undone. The red button works after 3 seconds.",
                )
            ),
            action: Pending::TaskDelete { id, updated_at },
        },
        TasksOp::List | TasksOp::Bad => tasks_usage(language),
    }
}

/// The task as it is now, if it did not change since the card was shown.
async fn unchanged_task(
    app: &AppHandle,
    id: &TaskId,
    updated_at: &str,
    language: &str,
) -> Result<ScheduledTask, Applied> {
    let tasks = sorted_tasks(app).await.map_err(failed)?;
    match tasks.into_iter().find(|task| &task.id == id) {
        Some(task) if task.updated_at.as_str() == updated_at => Ok(task),
        Some(_) => Err(stale(language)),
        None => Err(failed(tr(
            language,
            "Vazifa topilmadi, u allaqachon o'chirilgan bo'lishi mumkin.",
            "Задача не найдена, возможно, она уже удалена.",
            "The task was not found; it may already be deleted.",
        ))),
    }
}

// ---- Applying a confirmed change ----

pub(super) async fn apply(app: &AppHandle, action: Pending, language: &str) -> Applied {
    match action {
        Pending::Resume => match crate::resume_automation(app.clone(), state(app)) {
            Ok(_) => Applied {
                kind: EntryKind::Text,
                text: tr(
                    language,
                    "Avtomatlashtirish davom etmoqda.",
                    "Автоматизация возобновлена.",
                    "Automation is running again.",
                ),
                client: None,
            },
            Err(error_value) => failed(error_value),
        },
        Pending::Note { account, chat, title, before, after } => {
            match crate::get_telegram_chat_ai_note(state(app), account.clone(), chat.clone()).await
            {
                Ok(current) if current == before => {}
                Ok(_) => return stale(language),
                Err(error_value) => return failed(error_value),
            }
            match crate::set_telegram_chat_ai_note(state(app), account, chat, after).await {
                Ok(_) => Applied {
                    kind: EntryKind::Text,
                    text: format!(
                        "{} {title}.",
                        tr(language, "Eslatma saqlandi:", "Заметка сохранена:", "Note saved:")
                    ),
                    client: None,
                },
                Err(error_value) => failed(error_value),
            }
        }
        Pending::Answers { before, after } => {
            match crate::get_ai_answers(state(app)) {
                Ok(current) if current == before => {}
                Ok(_) => return stale(language),
                Err(error_value) => return failed(error_value),
            }
            match crate::set_ai_answers(state(app), after) {
                Ok(_) => saved(language),
                Err(error_value) => failed(error_value),
            }
        }
        Pending::Runtime { before, after } => {
            if crate::get_runtime_settings(state(app)) != before {
                return stale(language);
            }
            match crate::set_runtime_settings(app.clone(), state(app), after) {
                Ok(settings) => {
                    let _ = app.emit(RUNTIME_SETTINGS_EVENT, &settings);
                    saved(language)
                }
                Err(error_value) => failed(error_value),
            }
        }
        Pending::Autostart { before, after } => {
            if crate::get_runtime_settings(state(app)).autostart_enabled != before {
                return stale(language);
            }
            match crate::set_autostart(app.clone(), state(app), after) {
                Ok(settings) => {
                    let _ = app.emit(RUNTIME_SETTINGS_EVENT, &settings);
                    saved(language)
                }
                Err(error_value) => failed(error_value),
            }
        }
        Pending::AutoReply { before, after } => {
            match auto_reply(app) {
                Ok(current) if current == before => {}
                Ok(_) => return stale(language),
                Err(error_value) => return failed(error_value),
            }
            match crate::set_telegram_auto_reply(state(app), after) {
                Ok(_) => saved(language),
                Err(error_value) => failed(error_value),
            }
        }
        Pending::AiUpdate { before, after } => {
            if stored_connection(app, &before.id).as_ref() != Some(&before) {
                return stale(language);
            }
            // An empty key keeps the stored key; chat never carries keys.
            match crate::update_ai_connection(state(app), before.id.clone(), after, String::new()) {
                Ok(_) => saved(language),
                Err(error_value) => failed(error_value),
            }
        }
        Pending::AiMove { order, id, up } => {
            let current: Vec<String> = match crate::list_ai_connections(state(app)) {
                Ok(views) => views.into_iter().map(|view| view.id).collect(),
                Err(error_value) => return failed(error_value),
            };
            if current != order {
                return stale(language);
            }
            match crate::move_ai_connection(state(app), id, up) {
                Ok(_) => saved(language),
                Err(error_value) => failed(error_value),
            }
        }
        Pending::Aliases { before, after } => {
            let Ok(ai) = crate::ai_runtime(&state(app)) else {
                return failed("AI state is unavailable".to_owned());
            };
            let Ok(mut runtime) = ai.lock() else {
                return failed("AI state is unavailable".to_owned());
            };
            if runtime.store.assistant.aliases != before {
                return stale(language);
            }
            let mut memory = runtime.store.assistant.clone();
            memory.aliases = after;
            match runtime.set_assistant_memory(memory) {
                Ok(()) => saved(language),
                Err(error_value) => failed(error_value),
            }
        }
        Pending::Client(action) => Applied { client: Some(action), ..saved(language) },
        // Sending goes through `outgoing` with its hold and key.
        Pending::Send(_) => failed("this message is sent by its own confirmation".to_owned()),
        Pending::ChatMode { account, chat, before, after } => {
            match access(app) {
                Ok(current) if mode_of(&current, &account, &chat) == before => {}
                Ok(_) => return stale(language),
                Err(error_value) => return failed(error_value),
            }
            // The same IPC as the Chats page: groups are checked again there.
            match crate::set_telegram_chat_ai_mode(state(app), account, chat, after).await {
                Ok(_) => saved(language),
                Err(error_value) => failed(error_value),
            }
        }
        Pending::TaskState { id, updated_at, after } => {
            if let Err(applied) = unchanged_task(app, &id, &updated_at, language).await {
                return applied;
            }
            match crate::set_task_state(state(app), id, after).await {
                Ok(_) => saved(language),
                Err(error_value) => failed(error_value),
            }
        }
        Pending::TaskRun { id, updated_at } => {
            if let Err(applied) = unchanged_task(app, &id, &updated_at, language).await {
                return applied;
            }
            match crate::run_task_now(state(app), id).await {
                Ok(true) => Applied {
                    kind: EntryKind::Text,
                    text: tr(
                        language,
                        "Vazifa ishga tushirildi. Natija: /hisobot yoki \"Vazifalar\" sahifasi.",
                        "Задача запущена. Результат: /отчёт или страница «Задачи».",
                        "The task was started. Results: /report or the Tasks page.",
                    ),
                    client: None,
                },
                Ok(false) => failed(tr(
                    language,
                    "Vazifa hozir ishga tushmadi (u allaqachon ishlayapti yoki ruxsat yo'q).",
                    "Задача сейчас не запустилась (уже выполняется или нет разрешения).",
                    "The task did not start now (it is already running or not permitted).",
                )),
                Err(error_value) => failed(error_value),
            }
        }
        Pending::TaskDelete { id, updated_at } => {
            if let Err(applied) = unchanged_task(app, &id, &updated_at, language).await {
                return applied;
            }
            match crate::delete_task(app.clone(), state(app), id).await {
                Ok(()) => Applied {
                    kind: EntryKind::Text,
                    text: tr(
                        language,
                        "Vazifa o'chirildi.",
                        "Задача удалена.",
                        "The task was deleted.",
                    ),
                    client: None,
                },
                Err(error_value) => failed(error_value),
            }
        }
    }
}

/// The confirmation's risk shown to the owner for `/resume`.
pub(super) fn resume_risk() -> Risk {
    commands::find("resume").map_or(Risk::Reversible, |spec| spec.risk)
}
