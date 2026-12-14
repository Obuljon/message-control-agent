//! Chat commands (ADR-0039): one registry of what the assistant chat can
//! control, the parser for messages that start with `/`, and the check that
//! keeps key-like text away from the AI. Commands never get their own write
//! path: they call the same functions as the pages and the tray.

use serde::Serialize;

/// How careful a command is (ADR-0039 point 3). Always taken from the
/// registry, never from the AI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Risk {
    Read,
    Reversible,
    People,
    /// Deleting tasks: Yes works only after a short delay.
    Destructive,
    Secret,
    Local,
}

/// What the chat can do with a command today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Readiness {
    /// Runs in Rust without AI.
    Now,
    /// Goes to the task-form conversation of ADR-0038.
    Form,
    /// Listed, but used from its page until a later step.
    Page,
}

#[derive(Debug)]
pub(crate) struct Spec {
    pub(crate) name: &'static str,
    /// Uzbek and Russian aliases.
    pub(crate) aliases: &'static [&'static str],
    pub(crate) risk: Risk,
    pub(crate) needs_ai: bool,
    pub(crate) readiness: Readiness,
}

pub(crate) const REGISTRY: &[Spec] = &[
    Spec {
        name: "help",
        aliases: &["yordam", "помощь"],
        risk: Risk::Read,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "status",
        aliases: &["holat", "статус"],
        risk: Risk::Read,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "task",
        aliases: &["vazifa", "задача"],
        risk: Risk::People,
        needs_ai: true,
        readiness: Readiness::Form,
    },
    Spec {
        name: "mission",
        aliases: &["suhbat", "беседа"],
        risk: Risk::People,
        needs_ai: true,
        readiness: Readiness::Form,
    },
    Spec {
        name: "tasks",
        aliases: &["vazifalar", "задачи"],
        risk: Risk::Read,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "report",
        aliases: &["hisobot", "отчёт", "отчет"],
        risk: Risk::Read,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "send",
        aliases: &["yubor", "отправить"],
        risk: Risk::People,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "auto",
        aliases: &["avto", "авто"],
        risk: Risk::People,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "note",
        aliases: &["eslatma", "заметка"],
        risk: Risk::Reversible,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "alias",
        aliases: &["taxallus", "псевдоним"],
        risk: Risk::Reversible,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "answers",
        aliases: &["javoblar", "ответы"],
        risk: Risk::Reversible,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "ai",
        aliases: &["ии"],
        risk: Risk::Reversible,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "pause",
        aliases: &["pauza", "пауза"],
        risk: Risk::Reversible,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "resume",
        aliases: &["davom", "продолжить"],
        risk: Risk::Reversible,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "stop",
        aliases: &["toxtat", "стоп"],
        risk: Risk::Local,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "settings",
        aliases: &["sozlamalar", "настройки"],
        risk: Risk::Reversible,
        needs_ai: false,
        readiness: Readiness::Now,
    },
    Spec {
        name: "accounts",
        aliases: &["akkauntlar", "аккаунты"],
        risk: Risk::Secret,
        needs_ai: false,
        readiness: Readiness::Page,
    },
];

/// One line of the autocomplete list and of `/help`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct CommandInfo {
    pub(crate) name: &'static str,
    /// The alias in the owner's language, if it has one.
    pub(crate) alias: Option<&'static str>,
    pub(crate) description: &'static str,
    pub(crate) risk: Risk,
    pub(crate) needs_ai: bool,
    pub(crate) readiness: Readiness,
}

fn alias_for(spec: &Spec, language: &str) -> Option<&'static str> {
    let cyrillic = |alias: &&str| alias.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    match language {
        "uz" => spec.aliases.iter().copied().find(|alias| !cyrillic(alias)),
        "ru" => spec.aliases.iter().copied().find(cyrillic),
        _ => None,
    }
}

pub(crate) fn describe(name: &str, language: &str) -> &'static str {
    match (name, language) {
        ("help", "ru") => "список команд и примеры",
        ("help", "en") => "list of commands and examples",
        ("help", _) => "buyruqlar ro'yxati va misollar",
        ("status", "ru") => "автоматизация, AI, открытые проверки, кто не ответил",
        ("status", "en") => "automation, AI connections, open check-ins, who has not answered",
        ("status", _) => "avtomatlashtirish, AI ulanishlari, ochiq tekshiruvlar, kim javob bermadi",
        ("task", "ru") => "новая задача по расписанию",
        ("task", "en") => "new scheduled task",
        ("task", _) => "yangi rejali vazifa",
        ("mission", "ru") => "беседа с одним человеком (AI)",
        ("mission", "en") => "conversation with one person (AI)",
        ("mission", _) => "bitta odam bilan suhbat (AI)",
        ("tasks", "ru") => "список задач: включить, выключить, запустить, удалить",
        ("tasks", "en") => "list of tasks: enable, disable, run, delete",
        ("tasks", _) => "vazifalar: yoqish, o'chirish, ishga tushirish, yo'qotish",
        ("report", "ru") => "результаты проверок и бесед",
        ("report", "en") => "results of check-ins and conversations",
        ("report", _) => "tekshiruv va suhbat natijalari",
        ("send", "ru") => "отправить ваш текст одному чату",
        ("send", "en") => "send your text to one chat",
        ("send", _) => "matningizni bitta chatga yuborish",
        ("auto", "ru") => "режим AI для чата",
        ("auto", "en") => "AI mode of a chat",
        ("auto", _) => "chatning AI rejimi",
        ("note", "ru") => "заметка о человеке",
        ("note", "en") => "note about a person",
        ("note", _) => "odam haqida eslatma",
        ("alias", "ru") => "короткое имя для человека или группы",
        ("alias", "en") => "a short name for a person or group",
        ("alias", _) => "odam yoki guruh uchun qisqa nom",
        ("answers", "ru") => "список ответов владельца",
        ("answers", "en") => "owner answer list",
        ("answers", _) => "egasining javoblar ro'yxati",
        ("ai", "ru") => "подключения AI",
        ("ai", "en") => "AI connections",
        ("ai", _) => "AI ulanishlari",
        ("pause", "ru") => "приостановить автоматизацию",
        ("pause", "en") => "pause automation",
        ("pause", _) => "avtomatlashtirishni to'xtatib turish",
        ("resume", "ru") => "возобновить автоматизацию",
        ("resume", "en") => "resume automation",
        ("resume", _) => "avtomatlashtirishni davom ettirish",
        ("stop", "ru") => "аварийная остановка",
        ("stop", "en") => "emergency stop",
        ("stop", _) => "favqulodda to'xtatish",
        ("settings", "ru") => "настройки",
        ("settings", "en") => "settings",
        ("settings", _) => "sozlamalar",
        ("accounts", "ru") => "аккаунты мессенджеров",
        ("accounts", "en") => "messenger accounts",
        ("accounts", _) => "messenjer akkauntlari",
        _ => "",
    }
}

pub(crate) fn list(language: &str) -> Vec<CommandInfo> {
    REGISTRY
        .iter()
        .map(|spec| CommandInfo {
            name: spec.name,
            alias: alias_for(spec, language),
            description: describe(spec.name, language),
            risk: spec.risk,
            needs_ai: spec.needs_ai,
            readiness: spec.readiness,
        })
        .collect()
}

pub(crate) fn find(word: &str) -> Option<&'static Spec> {
    let word = word.to_lowercase();
    REGISTRY.iter().find(|spec| spec.name == word || spec.aliases.contains(&word.as_str()))
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Parsed<'a> {
    /// Not a command: the ordinary chat.
    Plain,
    Known {
        spec: &'static Spec,
        rest: &'a str,
    },
    /// Starts with `/` but names no command; the nearest ones, as `/name`.
    Unknown {
        near: Vec<String>,
    },
}

impl PartialEq for Spec {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}
impl Eq for Spec {}

pub(crate) fn parse(text: &str) -> Parsed<'_> {
    let text = text.trim();
    let Some(body) = text.strip_prefix('/') else {
        return Parsed::Plain;
    };
    let end = body.find(char::is_whitespace).unwrap_or(body.len());
    let (word, rest) = body.split_at(end);
    if word.is_empty() {
        return Parsed::Known { spec: &REGISTRY[0], rest: rest.trim() };
    }
    match find(word) {
        Some(spec) => Parsed::Known { spec, rest: rest.trim() },
        None => Parsed::Unknown { near: nearest(word) },
    }
}

/// Up to three commands whose name or alias starts like `word` or is a
/// couple of typos away.
fn nearest(word: &str) -> Vec<String> {
    let word = word.to_lowercase();
    let mut scored: Vec<(usize, &str)> = Vec::new();
    for spec in REGISTRY {
        let best = std::iter::once(spec.name)
            .chain(spec.aliases.iter().copied())
            .map(|candidate| {
                if candidate.starts_with(&word) || word.starts_with(candidate) {
                    0
                } else {
                    distance(&word, candidate)
                }
            })
            .min()
            .unwrap_or(usize::MAX);
        if best <= 2 {
            scored.push((best, spec.name));
        }
    }
    scored.sort_by_key(|(score, _)| *score);
    scored.into_iter().take(3).map(|(_, name)| format!("/{name}")).collect()
}

fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let current = row[j + 1];
            row[j + 1] = if ca == cb { previous } else { 1 + previous.min(row[j]).min(row[j + 1]) };
            previous = current;
        }
    }
    row[b.len()]
}

const KEY_PREFIXES: &[&str] = &[
    "sk-",
    "sk_",
    "aiza",
    "gsk_",
    "xai-",
    "hf_",
    "ghp_",
    "gho_",
    "github_pat_",
    "glpat-",
    "pk_live_",
    "rk_live_",
    "pplx-",
    "r8_",
];

/// Whether a message looks like it carries an API key, token or hash
/// (ADR-0039 point 3, "secret"): such text never reaches the AI or the
/// transcript. Errs on the careful side.
pub(crate) fn looks_like_secret(text: &str) -> bool {
    text.split(|c: char| {
        c.is_whitespace() || matches!(c, '"' | '\'' | '`' | ',' | ';' | '(' | ')' | '<' | '>')
    })
    .map(|token| token.trim_matches(|c: char| matches!(c, '.' | ':' | '!' | '?')))
    .any(token_is_secret)
}

fn token_is_secret(token: &str) -> bool {
    if token.contains("://") || token.contains('@') {
        return false;
    }
    let lower = token.to_ascii_lowercase();
    if token.len() >= 20 && KEY_PREFIXES.iter().any(|prefix| lower.starts_with(prefix)) {
        return true;
    }
    // A Telegram bot token: digits, a colon, a long random tail.
    if let Some((id, tail)) = token.split_once(':')
        && (6..=12).contains(&id.len())
        && id.chars().all(|c| c.is_ascii_digit())
        && tail.len() >= 30
        && tail.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        return true;
    }
    // A long random string (keys, API hashes): letters and digits mixed.
    token.len() >= 32
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '/' | '='))
        && token.chars().any(|c| c.is_ascii_digit())
        && token.chars().any(|c| c.is_ascii_alphabetic())
        && !token.contains('/')
}

// ---- Sub-commands (ADR-0039 step 2) ----
//
// Parsed without AI. Words are compared in lower case with the typographic
// apostrophes of Uzbek (’ ʻ `) folded into '.

pub(crate) fn fold(word: &str) -> String {
    word.to_lowercase().replace(['’', 'ʻ', 'ʼ', '`', '‘'], "'")
}

fn is_word(word: &str, options: &[&str]) -> bool {
    options.contains(&fold(word).as_str())
}

/// The first word and the rest, both trimmed.
fn first_word(text: &str) -> (&str, &str) {
    let text = text.trim();
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    let (word, rest) = text.split_at(end);
    (word, rest.trim())
}

const ON: &[&str] = &["on", "yoq", "yoqish", "ha", "enable", "true", "1", "вкл", "включить", "да"];
const OFF: &[&str] =
    &["off", "o'chir", "o'chirish", "yo'q", "disable", "false", "0", "выкл", "выключить", "нет"];

fn switch(word: &str) -> Option<bool> {
    if is_word(word, ON) {
        Some(true)
    } else if is_word(word, OFF) {
        Some(false)
    } else {
        None
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AiOp {
    List,
    Test(String),
    Enable(String, bool),
    Move(String, bool),
    Capacity(String, u8),
    /// Keys and new connections: only in the protected form.
    Secret,
    Bad,
}

pub(crate) fn parse_ai(rest: &str) -> AiOp {
    let (word, target) = first_word(rest);
    if word.is_empty() || is_word(word, &["list", "ro'yxat", "список"]) {
        return AiOp::List;
    }
    if is_word(
        word,
        &["key", "kalit", "ключ", "add", "qo'sh", "qo'shish", "добавить", "new", "yangi"],
    ) {
        return AiOp::Secret;
    }
    if target.is_empty() {
        return AiOp::Bad;
    }
    let target = target.to_owned();
    if is_word(word, &["test", "sina", "sinash", "тест", "проверить"]) {
        return AiOp::Test(target);
    }
    if let Some(on) = switch(word) {
        return AiOp::Enable(target, on);
    }
    if is_word(word, &["up", "yuqori", "yuqoriga", "вверх"]) {
        return AiOp::Move(target, true);
    }
    if is_word(word, &["down", "past", "pastga", "вниз"]) {
        return AiOp::Move(target, false);
    }
    if is_word(word, &["capacity", "sig'im", "ёмкость", "емкость"]) {
        let Some((name, count)) = target.rsplit_once(char::is_whitespace) else {
            return AiOp::Bad;
        };
        return match count.parse::<u8>() {
            Ok(count) if (1..=8).contains(&count) && !name.trim().is_empty() => {
                AiOp::Capacity(name.trim().to_owned(), count)
            }
            _ => AiOp::Bad,
        };
    }
    AiOp::Bad
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AnswersOp {
    List,
    Add { question: String, answer: String },
    Remove(usize),
    Bad,
}

pub(crate) fn parse_answers(rest: &str) -> AnswersOp {
    let (word, tail) = first_word(rest);
    if word.is_empty() || is_word(word, &["list", "ro'yxat", "список"]) {
        return AnswersOp::List;
    }
    if is_word(word, &["add", "qo'sh", "qo'shish", "добавить"]) {
        return match tail.split_once('=') {
            Some((question, answer))
                if !question.trim().is_empty() && !answer.trim().is_empty() =>
            {
                AnswersOp::Add {
                    question: question.trim().to_owned(),
                    answer: answer.trim().to_owned(),
                }
            }
            _ => AnswersOp::Bad,
        };
    }
    if is_word(word, &["remove", "delete", "o'chir", "olib", "удалить", "убрать"]) {
        return match tail.parse::<usize>() {
            Ok(number) if number >= 1 => AnswersOp::Remove(number),
            _ => AnswersOp::Bad,
        };
    }
    AnswersOp::Bad
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SettingOp {
    Show,
    Notifications(bool),
    Tray(bool),
    Autostart(bool),
    Marker(bool),
    Delay(u32),
    Language(&'static str),
    Theme(&'static str),
    /// Global shortcut for the assistant; empty turns it off.
    Shortcut(String),
    /// The shared rate limits are fixed; they cannot be changed from chat.
    RateLimits,
    Bad,
}

pub(crate) fn parse_settings(rest: &str) -> SettingOp {
    let (key, value) = first_word(rest);
    if key.is_empty() {
        return SettingOp::Show;
    }
    let whole = value;
    if is_word(key, &["shortcut", "tugma", "сочетание", "хоткей"]) {
        return match whole {
            "" => SettingOp::Bad,
            text if switch(text) == Some(false) => SettingOp::Shortcut(String::new()),
            text => SettingOp::Shortcut(text.replace(' ', "")),
        };
    }
    let (value, _) = first_word(value);
    let on = switch(value);
    let with_switch = |make: fn(bool) -> SettingOp| on.map_or(SettingOp::Bad, make);
    if is_word(key, &["notifications", "bildirishnoma", "bildirishnomalar", "уведомления"])
    {
        return with_switch(SettingOp::Notifications);
    }
    if is_word(key, &["tray", "трей"]) {
        return with_switch(SettingOp::Tray);
    }
    if is_word(key, &["autostart", "avtostart", "автозапуск"]) {
        return with_switch(SettingOp::Autostart);
    }
    if is_word(key, &["marker", "belgi", "маркер"]) {
        return with_switch(SettingOp::Marker);
    }
    if is_word(key, &["delay", "kechikish", "задержка"]) {
        return value.parse::<u32>().map_or(SettingOp::Bad, SettingOp::Delay);
    }
    if is_word(key, &["language", "til", "язык"]) {
        return match fold(value).as_str() {
            "uz" | "o'zbek" | "uzbek" | "узбекский" => SettingOp::Language("uz"),
            "ru" | "rus" | "russian" | "русский" => SettingOp::Language("ru"),
            "en" | "ingliz" | "english" | "английский" => SettingOp::Language("en"),
            _ => SettingOp::Bad,
        };
    }
    if is_word(key, &["theme", "mavzu", "тема"]) {
        return match fold(value).as_str() {
            "dark" | "qorong'i" | "тёмная" | "темная" => SettingOp::Theme("dark"),
            "light" | "yorug'" | "светлая" => SettingOp::Theme("light"),
            "mint" | "yalpiz" | "мятная" => SettingOp::Theme("mint"),
            _ => SettingOp::Bad,
        };
    }
    if is_word(key, &["limits", "limit", "limitlar", "лимиты"]) {
        return SettingOp::RateLimits;
    }
    SettingOp::Bad
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AliasOp {
    List,
    Set { name: String, target: String },
    Remove(String),
    Bad,
}

/// `/alias`, `/alias boss = @Sardor`, `/alias boss -`.
pub(crate) fn parse_alias(rest: &str) -> AliasOp {
    let rest = rest.trim();
    if rest.is_empty() {
        return AliasOp::List;
    }
    if let Some((name, target)) = rest.split_once('=') {
        let (name, target) = (name.trim().trim_start_matches('@'), target.trim());
        if super::memory::valid_alias_name(name) && !target.is_empty() {
            return AliasOp::Set { name: name.to_owned(), target: target.to_owned() };
        }
        return AliasOp::Bad;
    }
    match rest.strip_suffix('-').map(str::trim) {
        Some(name) if super::memory::valid_alias_name(name) => {
            AliasOp::Remove(name.trim_start_matches('@').to_owned())
        }
        _ => AliasOp::Bad,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoteOp {
    Show,
    /// `+ text`: added below the current text.
    Append(String),
    /// `= text` (or the older `: text`): the free text is replaced; the
    /// fields stay.
    Replace(String),
    /// `-`: the whole note is removed.
    Delete,
    /// `draft`: the AI suggests a note from the chat's recent history.
    Draft,
    /// `<field> <value>` (`<field> -` clears it).
    Field(crate::chat_note::NoteField, Option<String>),
}

/// `/note <person> [+ text | = text | - | draft | <field> <value>]`.
/// None when no person is named.
pub(crate) fn parse_note(rest: &str) -> Option<(String, NoteOp)> {
    let rest = rest.trim();
    let words: Vec<&str> = rest.split_whitespace().collect();
    let at = words.iter().enumerate().skip(1).find_map(|(index, word)| {
        let op = match fold(word).as_str() {
            "+" | "=" | "-" => Some(()),
            "draft" | "qoralama" | "черновик" => Some(()),
            _ if crate::chat_note::NoteField::from_word(word).is_some() => Some(()),
            _ => None,
        };
        op.map(|()| index)
    });
    let Some(at) = at else {
        // The step-2 form: `<person>: <text>` replaces, `<person>: -` removes.
        return match rest.split_once(':') {
            Some((name, text)) if !name.trim().is_empty() => Some((
                name.trim().to_owned(),
                match text.trim() {
                    "" => NoteOp::Show,
                    "-" => NoteOp::Delete,
                    text => NoteOp::Replace(text.to_owned()),
                },
            )),
            Some(_) => None,
            None if rest.is_empty() => None,
            None => Some((rest.to_owned(), NoteOp::Show)),
        };
    };
    let name = words[..at].join(" ").trim_end_matches(':').trim().to_owned();
    if name.is_empty() {
        return None;
    }
    let value = words[at + 1..].join(" ");
    let op = match fold(words[at]).as_str() {
        "+" if !value.is_empty() => NoteOp::Append(value),
        "=" if !value.is_empty() => NoteOp::Replace(value),
        "-" if value.is_empty() => NoteOp::Delete,
        "draft" | "qoralama" | "черновик" if value.is_empty() => NoteOp::Draft,
        word => match crate::chat_note::NoteField::from_word(word) {
            Some(field) if value == "-" => NoteOp::Field(field, None),
            Some(field) if !value.is_empty() => NoteOp::Field(field, Some(value)),
            _ => return None,
        },
    };
    Some((name, op))
}

/// Which titles a typed name means: exact matches (case ignored) if any,
/// else titles containing every typed word.
pub(crate) fn match_titles(titles: &[&str], query: &str) -> Vec<usize> {
    let query = query.trim().trim_start_matches('@').to_lowercase();
    let exact: Vec<usize> = titles
        .iter()
        .enumerate()
        .filter(|(_, title)| title.to_lowercase() == query)
        .map(|(index, _)| index)
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    titles
        .iter()
        .enumerate()
        .filter(|(_, title)| {
            let title = title.to_lowercase();
            words.iter().all(|word| title.contains(word))
        })
        .map(|(index, _)| index)
        .collect()
}

/// A list item by its number (1-based) or by a name that matches only it.
pub(crate) fn pick(labels: &[&str], target: &str) -> Option<usize> {
    if let Ok(number) = target.trim().parse::<usize>() {
        return (1..=labels.len()).contains(&number).then(|| number - 1);
    }
    match match_titles(labels, target).as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

// ---- People-risk and destructive sub-commands (ADR-0039 step 5) ----

/// `/send <person>: text`, `/send <person> "text"` or `/send @name text`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SendOp {
    pub(crate) name: String,
    /// What stood between an `@name` and the text, such as "ertaga 9 da".
    pub(crate) when: String,
    /// Sent exactly as written.
    pub(crate) text: String,
    /// Everything after an `@name` (unquoted form): the text to use when
    /// `when` turns out not to be a time.
    pub(crate) whole: String,
}

const QUOTES: &[(char, char)] = &[('"', '"'), ('«', '»'), ('“', '”'), ('„', '“')];

/// None when the person or the text is missing.
pub(crate) fn parse_send(rest: &str) -> Option<SendOp> {
    let rest = rest.trim();
    let quoted = QUOTES.iter().find_map(|(open, close)| {
        let start = rest.find(*open)?;
        let inner = &rest[start + open.len_utf8()..];
        let end = inner.rfind(*close)?;
        inner[end + close.len_utf8()..].trim().is_empty().then(|| (&rest[..start], &inner[..end]))
    });
    let whole = match quoted {
        None if rest.starts_with('@') => first_word(rest).1.to_owned(),
        _ => String::new(),
    };
    let (head, text) = if let Some((head, text)) = quoted {
        (head.trim().trim_end_matches(':').trim(), text.trim())
    } else if let Some((head, text)) = rest.split_once(':') {
        (head.trim(), text.trim())
    } else if rest.starts_with('@') {
        // `@name text`: the token is the person, the rest is the text.
        let (token, text) = first_word(rest);
        (token, text)
    } else {
        return None;
    };
    if head.is_empty() || text.is_empty() {
        return None;
    }
    let (name, when) = if head.starts_with('@') {
        let (token, when) = first_word(head);
        (token.to_owned(), when.to_owned())
    } else {
        (head.to_owned(), String::new())
    };
    Some(SendOp { name, when, text: text.to_owned(), whole })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChatModeWord {
    Off,
    Suggest,
    Auto,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AutoOp {
    /// Shows the switches and the chats with a chosen mode.
    Show,
    /// Shows one chat's mode.
    Chat(String),
    SetChat(String, ChatModeWord),
    /// The reply-to-everyone switch (ADR-0035).
    Everyone(bool),
    /// The automatic-reply switch itself.
    Replies(bool),
    Bad,
}

fn mode_word(word: &str) -> Option<ChatModeWord> {
    match fold(word).as_str() {
        "off" | "o'chiq" | "o'chir" | "yo'q" | "выкл" | "выключить" => {
            Some(ChatModeWord::Off)
        }
        "suggest" | "taklif" | "подсказка" | "подсказки" => {
            Some(ChatModeWord::Suggest)
        }
        "auto" | "avto" | "авто" => Some(ChatModeWord::Auto),
        _ => None,
    }
}

/// `/auto`, `/auto <chat>`, `/auto <chat> off|suggest|auto`,
/// `/auto everyone on|off`, `/auto replies on|off`.
pub(crate) fn parse_auto(rest: &str) -> AutoOp {
    let rest = rest.trim();
    if rest.is_empty() {
        return AutoOp::Show;
    }
    let (key, value) = first_word(rest);
    if is_word(key, &["everyone", "hammaga", "всем"]) {
        return switch(value).map_or(AutoOp::Bad, AutoOp::Everyone);
    }
    if is_word(key, &["replies", "javoblar", "автоответы", "javob"]) {
        return switch(value).map_or(AutoOp::Bad, AutoOp::Replies);
    }
    let words: Vec<&str> = rest.split_whitespace().collect();
    if words.len() >= 2
        && let Some(mode) = mode_word(words[words.len() - 1])
    {
        let name = words[..words.len() - 1].join(" ");
        return AutoOp::SetChat(name.trim_end_matches(':').trim().to_owned(), mode);
    }
    AutoOp::Chat(rest.to_owned())
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TasksOp {
    List,
    Enable(String),
    Disable(String),
    Run(String),
    Delete(String),
    Bad,
}

/// `/tasks`, `/tasks on|off|run|delete <number or name>`.
pub(crate) fn parse_tasks(rest: &str) -> TasksOp {
    let rest = rest.trim();
    if rest.is_empty() {
        return TasksOp::List;
    }
    let (key, target) = first_word(rest);
    if target.is_empty() {
        return TasksOp::Bad;
    }
    let target = target.to_owned();
    match fold(key).as_str() {
        "on" | "yoq" | "enable" | "вкл" | "включить" => TasksOp::Enable(target),
        "off" | "o'chir" | "disable" | "выкл" | "выключить" => {
            TasksOp::Disable(target)
        }
        "run" | "ishga" | "ishlat" | "запусти" | "запустить" => {
            TasksOp::Run(target)
        }
        "delete" | "del" | "yo'qot" | "удали" | "удалить" => TasksOp::Delete(target),
        _ => TasksOp::Bad,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_takes_the_person_and_the_exact_text() {
        assert_eq!(
            parse_send("Aziz Karimov: Salom, ertaga 9 da kelasizmi?"),
            Some(SendOp {
                name: "Aziz Karimov".to_owned(),
                when: String::new(),
                text: "Salom, ertaga 9 da kelasizmi?".to_owned(),
                whole: String::new(),
            })
        );
        assert_eq!(
            parse_send("@Aziz_Karimov \"Salom: hammasi joyida\""),
            Some(SendOp {
                name: "@Aziz_Karimov".to_owned(),
                when: String::new(),
                text: "Salom: hammasi joyida".to_owned(),
                whole: String::new(),
            })
        );
        assert_eq!(
            parse_send("@aziz ertaga 9 da: Salom"),
            Some(SendOp {
                name: "@aziz".to_owned(),
                when: "ertaga 9 da".to_owned(),
                text: "Salom".to_owned(),
                whole: "ertaga 9 da: Salom".to_owned(),
            })
        );
        assert_eq!(
            parse_send("@aziz Salom qalaysiz").map(|op| (op.name, op.text)),
            Some(("@aziz".to_owned(), "Salom qalaysiz".to_owned()))
        );
        assert_eq!(parse_send("Aziz"), None);
        assert_eq!(parse_send("Aziz:"), None);
        assert_eq!(parse_send(": salom"), None);
    }

    #[test]
    fn auto_and_tasks_sub_commands() {
        assert_eq!(parse_auto(""), AutoOp::Show);
        assert_eq!(parse_auto("@aziz"), AutoOp::Chat("@aziz".to_owned()));
        assert_eq!(
            parse_auto("Aziz Karimov taklif"),
            AutoOp::SetChat("Aziz Karimov".to_owned(), ChatModeWord::Suggest)
        );
        assert_eq!(
            parse_auto("@aziz avto"),
            AutoOp::SetChat("@aziz".to_owned(), ChatModeWord::Auto)
        );
        assert_eq!(parse_auto("hammaga yoq"), AutoOp::Everyone(true));
        assert_eq!(parse_auto("всем выкл"), AutoOp::Everyone(false));
        assert_eq!(parse_auto("hammaga balki"), AutoOp::Bad);
        assert_eq!(parse_tasks(""), TasksOp::List);
        assert_eq!(parse_tasks("yoq 2"), TasksOp::Enable("2".to_owned()));
        assert_eq!(parse_tasks("o’chir Hisobot"), TasksOp::Disable("Hisobot".to_owned()));
        assert_eq!(parse_tasks("ishga 1"), TasksOp::Run("1".to_owned()));
        assert_eq!(parse_tasks("yo'qot 3"), TasksOp::Delete("3".to_owned()));
        assert_eq!(parse_tasks("yo'qot"), TasksOp::Bad);
        assert_eq!(parse_tasks("nima 3"), TasksOp::Bad);
        assert_eq!(find("yubor").map(|spec| spec.risk), Some(Risk::People));
    }

    #[test]
    fn plain_text_is_not_a_command() {
        assert_eq!(parse("Every day remind the team"), Parsed::Plain);
        assert_eq!(parse("  hello /status"), Parsed::Plain);
    }

    #[test]
    fn names_and_aliases_resolve_to_the_canonical_command() {
        for (text, name) in [
            ("/status", "status"),
            ("/HOLAT", "status"),
            ("/vazifa har kuni 9 da", "task"),
            ("/задача завтра", "task"),
            ("/отчет", "report"),
            ("/стоп", "stop"),
            ("/", "help"),
        ] {
            match parse(text) {
                Parsed::Known { spec, .. } => assert_eq!(spec.name, name, "{text}"),
                other => panic!("{text}: {other:?}"),
            }
        }
        match parse("/vazifa  har kuni 9 da ") {
            Parsed::Known { rest, .. } => assert_eq!(rest, "har kuni 9 da"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn unknown_commands_get_suggestions_and_no_ai() {
        assert_eq!(parse("/xyz"), Parsed::Unknown { near: Vec::new() });
        match parse("/stauts") {
            Parsed::Unknown { near } => {
                assert_eq!(near.first().map(String::as_str), Some("/status"))
            }
            other => panic!("{other:?}"),
        }
        match parse("/vaz") {
            Parsed::Unknown { near } => assert!(near.contains(&"/task".to_owned())),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn every_command_has_descriptions_and_unique_words() {
        let mut words = std::collections::BTreeSet::new();
        for spec in REGISTRY {
            for language in ["uz", "ru", "en"] {
                assert!(!describe(spec.name, language).is_empty(), "{} {language}", spec.name);
            }
            for word in std::iter::once(spec.name).chain(spec.aliases.iter().copied()) {
                assert!(words.insert(word), "duplicate {word}");
            }
        }
        assert_eq!(
            list("uz").iter().find(|c| c.name == "task").and_then(|c| c.alias),
            Some("vazifa")
        );
        assert_eq!(
            list("ru").iter().find(|c| c.name == "task").and_then(|c| c.alias),
            Some("задача")
        );
    }

    #[test]
    fn risk_comes_from_the_registry() {
        assert_eq!(find("auto").map(|spec| spec.risk), Some(Risk::People));
        assert_eq!(find("stop").map(|spec| spec.risk), Some(Risk::Local));
        assert_eq!(find("accounts").map(|spec| spec.risk), Some(Risk::Secret));
        assert!(
            REGISTRY
                .iter()
                .filter(|spec| spec.readiness == Readiness::Now)
                .all(|spec| !spec.needs_ai)
        );
    }

    #[test]
    fn key_like_text_is_caught() {
        for text in [
            "my key is sk-proj-abcdefghijklmnop1234567890",
            "AIzaSyD-1234567890abcdefghijklmnopqrstu",
            "token 123456789:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw0",
            "hash 0123456789abcdef0123456789abcdef",
            "\"gsk_ABCDEFGHIJKLMNOPQRSTUV123\"",
        ] {
            assert!(looks_like_secret(text), "{text}");
        }
        for text in [
            "Every day at 9:00 remind the sales group",
            "https://example.com/some/really/long/path/1234567890abcdef",
            "write to user@example.com tomorrow at 10:30",
            "Aziz, Bobur va Dilshod 2026-12-14 kuni",
            "/status",
        ] {
            assert!(!looks_like_secret(text), "{text}");
        }
    }

    #[test]
    fn ai_sub_commands_parse_without_ai() {
        assert_eq!(parse_ai(""), AiOp::List);
        assert_eq!(parse_ai("test 2"), AiOp::Test("2".to_owned()));
        assert_eq!(parse_ai("o’chir Groq"), AiOp::Enable("Groq".to_owned(), false));
        assert_eq!(parse_ai("yoq 1"), AiOp::Enable("1".to_owned(), true));
        assert_eq!(parse_ai("вверх 3"), AiOp::Move("3".to_owned(), true));
        assert_eq!(parse_ai("capacity My Groq 4"), AiOp::Capacity("My Groq".to_owned(), 4));
        assert_eq!(parse_ai("capacity 1 9"), AiOp::Bad);
        assert_eq!(parse_ai("kalit"), AiOp::Secret);
        assert_eq!(parse_ai("test"), AiOp::Bad);
    }

    #[test]
    fn answer_and_setting_sub_commands_parse() {
        assert_eq!(parse_answers(""), AnswersOp::List);
        assert_eq!(
            parse_answers("qo'sh Narx qancha? = 100 ming"),
            AnswersOp::Add { question: "Narx qancha?".to_owned(), answer: "100 ming".to_owned() }
        );
        assert_eq!(parse_answers("add no separator"), AnswersOp::Bad);
        assert_eq!(parse_answers("удалить 2"), AnswersOp::Remove(2));
        assert_eq!(parse_answers("remove 0"), AnswersOp::Bad);
        assert_eq!(parse_settings(""), SettingOp::Show);
        assert_eq!(parse_settings("bildirishnoma o'chir"), SettingOp::Notifications(false));
        assert_eq!(parse_settings("marker yo'q"), SettingOp::Marker(false));
        assert_eq!(parse_settings("tray yoq"), SettingOp::Tray(true));
        assert_eq!(parse_settings("delay 45"), SettingOp::Delay(45));
        assert_eq!(parse_settings("til ru"), SettingOp::Language("ru"));
        assert_eq!(parse_settings("тема мятная"), SettingOp::Theme("mint"));
        assert_eq!(parse_settings("limits"), SettingOp::RateLimits);
        assert_eq!(
            parse_settings("tugma Ctrl + Shift + A"),
            SettingOp::Shortcut("Ctrl+Shift+A".to_owned())
        );
        assert_eq!(parse_settings("shortcut off"), SettingOp::Shortcut(String::new()));
        assert_eq!(parse_settings("marker maybe"), SettingOp::Bad);
    }

    #[test]
    fn alias_sub_commands_parse() {
        assert_eq!(parse_alias(""), AliasOp::List);
        assert_eq!(
            parse_alias("boss = @Sardor"),
            AliasOp::Set { name: "boss".to_owned(), target: "@Sardor".to_owned() }
        );
        assert_eq!(parse_alias("@boss -"), AliasOp::Remove("boss".to_owned()));
        assert_eq!(parse_alias("big boss = Sardor"), AliasOp::Bad);
        assert_eq!(parse_alias("boss ="), AliasOp::Bad);
        assert_eq!(find("taxallus").map(|spec| spec.name), Some("alias"));
    }

    #[test]
    fn notes_and_names_resolve() {
        use crate::chat_note::NoteField;
        assert_eq!(parse_note("Aziz"), Some(("Aziz".to_owned(), NoteOp::Show)));
        assert_eq!(
            parse_note("@Aziz + dizayner"),
            Some(("@Aziz".to_owned(), NoteOp::Append("dizayner".to_owned())))
        );
        assert_eq!(
            parse_note("Aziz Karimov = rasmiy yozing"),
            Some(("Aziz Karimov".to_owned(), NoteOp::Replace("rasmiy yozing".to_owned())))
        );
        assert_eq!(parse_note("@Aziz -"), Some(("@Aziz".to_owned(), NoteOp::Delete)));
        assert_eq!(parse_note("@Aziz qoralama"), Some(("@Aziz".to_owned(), NoteOp::Draft)));
        assert_eq!(
            parse_note("@Aziz murojaat siz"),
            Some(("@Aziz".to_owned(), NoteOp::Field(NoteField::Address, Some("siz".to_owned()))))
        );
        assert_eq!(
            parse_note("@Aziz role -"),
            Some(("@Aziz".to_owned(), NoteOp::Field(NoteField::Role, None)))
        );
        // The step-2 form still works.
        assert_eq!(
            parse_note("Aziz Karimov: dizayner, rasmiy yozing"),
            Some((
                "Aziz Karimov".to_owned(),
                NoteOp::Replace("dizayner, rasmiy yozing".to_owned())
            ))
        );
        assert_eq!(parse_note("Aziz: -"), Some(("Aziz".to_owned(), NoteOp::Delete)));
        assert_eq!(parse_note(": text"), None);
        assert_eq!(parse_note("@Aziz +"), None);
        let titles = ["Aziz Karimov", "Aziz", "Bobur Aliyev"];
        assert_eq!(match_titles(&titles, "aziz"), vec![1]);
        assert_eq!(match_titles(&titles, "karimov aziz"), vec![0]);
        assert_eq!(match_titles(&titles, "ali"), vec![2]);
        assert!(match_titles(&titles, "dilshod").is_empty());
        assert_eq!(pick(&titles, "3"), Some(2));
        assert_eq!(pick(&titles, "4"), None);
        assert_eq!(pick(&titles, "bobur"), Some(2));
    }
}
