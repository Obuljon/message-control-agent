//! The user guide the assistant answers from (ADR-0043).
//!
//! The guide text lives in `guide/{en,uz,ru}.md` (one `## <id>: <title>`
//! section per topic) so it can be read and edited like any document. This
//! module adds what Rust needs around it: which page and commands a topic is
//! about, the words that point to it, and a cheap local search that picks at
//! most two sections for a question. Only those sections go into an AI prompt,
//! so the prompt stays small; without an AI connection the same sections are
//! shown as they are.

const EN: &str = include_str!("../../guide/en.md");
const UZ: &str = include_str!("../../guide/uz.md");
const RU: &str = include_str!("../../guide/ru.md");

/// At most this many sections are picked for one question.
const MAX_PICKED: usize = 2;
/// A topic needs at least this score to be picked.
const MIN_SCORE: u32 = 2;

pub(crate) struct Topic {
    pub(crate) id: &'static str,
    /// Navigation page IDs the topic explains. Read by the coverage test, so
    /// a new page cannot be added without a guide topic.
    #[allow(dead_code, reason = "checked by tests only")]
    pub(crate) pages: &'static [&'static str],
    /// Registry command names the topic explains.
    pub(crate) commands: &'static [&'static str],
    /// Word stems (lowercase, `'` for every apostrophe) with a weight. A
    /// word of the question that starts with a stem scores its weight once.
    pub(crate) words: &'static [(&'static str, u32)],
    /// The task-form rules belong in the prompt when this topic is asked.
    pub(crate) task: bool,
}

pub(crate) const TOPICS: &[Topic] = &[
    Topic {
        id: "start",
        pages: &["overview"],
        commands: &["help"],
        words: &[
            ("boshla", 2),
            ("start", 2),
            ("begin", 2),
            ("нача", 2),
            ("birinchi", 1),
            ("first", 1),
            ("перв", 1),
            ("qo'llanma", 2),
            ("guide", 2),
            ("руководств", 2),
            ("imkoniyat", 2),
            ("feature", 2),
            ("возможност", 2),
            ("nima qila", 2),
            ("умеет", 2),
            ("what can", 2),
        ],
        task: false,
    },
    Topic {
        id: "telegram",
        pages: &["accounts"],
        commands: &["accounts"],
        words: &[
            ("telegram", 1),
            ("akkaunt", 2),
            ("account", 2),
            ("аккаунт", 2),
            ("qr", 2),
            ("telefon", 1),
            ("phone", 1),
            ("телефон", 1),
            ("kod", 1),
            ("code", 1),
            ("код", 1),
            ("parol", 2),
            ("password", 2),
            ("пароль", 2),
            ("ula", 1),
            ("connect", 1),
            ("подключ", 1),
            ("login", 2),
            ("kirish", 1),
            ("sign", 1),
            ("вход", 1),
            ("войти", 1),
            ("chiq", 1),
            ("logout", 2),
            ("log out", 2),
            ("выйти", 1),
        ],
        task: false,
    },
    Topic {
        id: "max",
        pages: &["accounts"],
        commands: &[],
        words: &[("max", 3), ("bot", 2), ("бот", 2), ("token", 1), ("токен", 1), ("viber", 2)],
        task: false,
    },
    Topic {
        id: "chats",
        pages: &["chats"],
        commands: &["send"],
        words: &[
            ("chat", 2),
            ("чат", 2),
            ("reply", 1),
            ("javob ber", 1),
            ("ответить", 1),
            ("xabar", 1),
            ("message", 1),
            ("сообщен", 1),
            ("yubor", 2),
            ("send", 2),
            ("отправ", 2),
            ("rasm", 1),
            ("photo", 1),
            ("фото", 1),
            ("ovozli", 1),
            ("voice", 1),
            ("голос", 1),
            ("hujjat", 1),
            ("document", 1),
            ("документ", 1),
            ("qidir", 1),
            ("search", 1),
            ("поиск", 1),
        ],
        task: false,
    },
    Topic {
        id: "chat_ai",
        pages: &["chats"],
        commands: &["auto"],
        words: &[
            ("taklif", 2),
            ("suggest", 2),
            ("подсказ", 2),
            ("avto", 1),
            ("auto", 1),
            ("авто", 1),
            ("rejim", 2),
            ("режим", 2),
            ("ai", 1),
            ("ии", 1),
            ("guruh", 1),
            ("group", 1),
            ("групп", 1),
            ("qoralama", 1),
            ("draft", 1),
            ("черновик", 1),
        ],
        task: false,
    },
    Topic {
        id: "ai_connections",
        pages: &["ai-models"],
        commands: &["ai"],
        words: &[
            ("kalit", 2),
            ("key", 2),
            ("ключ", 2),
            ("api", 2),
            ("provayder", 2),
            ("provider", 2),
            ("провайдер", 2),
            ("model", 2),
            ("модел", 2),
            ("groq", 3),
            ("gemini", 3),
            ("openrouter", 3),
            ("ulanish", 1),
            ("ai", 1),
            ("ии", 1),
            ("parallel", 2),
            ("limit", 1),
            ("лимит", 1),
        ],
        task: false,
    },
    Topic {
        id: "auto_replies",
        pages: &["ai-models"],
        commands: &["auto", "settings"],
        words: &[
            ("avtomatik", 2),
            ("automatic", 2),
            ("автоответ", 3),
            ("avtojavob", 3),
            ("kutish", 2),
            ("wait", 1),
            ("ждать", 1),
            ("marker", 2),
            ("belgi", 1),
            ("маркер", 2),
            ("ko'rsatma", 2),
            ("instruction", 2),
            ("инструкц", 2),
            ("hammaga", 1),
            ("everyone", 1),
            ("ai", 1),
            ("ии", 1),
            ("javob", 1),
            ("отвеча", 1),
            ("reply", 1),
            ("replies", 1),
            ("всем", 1),
            ("nomimdan", 3),
            ("behalf", 3),
            ("имени", 1),
        ],
        task: false,
    },
    Topic {
        id: "decisions",
        pages: &["ai-models"],
        commands: &[],
        words: &[
            ("qaror", 3),
            ("decision", 3),
            ("решени", 3),
            ("uchrashuv", 1),
            ("meeting", 1),
            ("встреч", 1),
        ],
        task: false,
    },
    Topic {
        id: "knowledge",
        pages: &["ai-models"],
        commands: &["answers"],
        words: &[
            ("javoblar", 2),
            ("answers", 2),
            ("ответы", 2),
            ("narx", 2),
            ("price", 2),
            ("цен", 1),
            ("manzil", 1),
            ("address", 1),
            ("адрес", 1),
            ("haqimda", 3),
            ("about", 1),
            ("обо", 1),
            ("standart", 2),
            ("standard", 2),
            ("стандарт", 2),
            ("faq", 2),
        ],
        task: false,
    },
    Topic {
        id: "notes",
        pages: &["chats"],
        commands: &["note", "alias"],
        words: &[
            ("eslatma", 1),
            ("note", 2),
            ("заметк", 3),
            ("taxallus", 3),
            ("alias", 3),
            ("псевдоним", 3),
            ("murojaat", 2),
            ("odam haqida", 2),
        ],
        task: false,
    },
    Topic {
        id: "tasks",
        pages: &["tasks", "workflows"],
        commands: &["task", "tasks", "report"],
        words: &[
            ("vazifa", 2),
            ("task", 2),
            ("задач", 2),
            ("jadval", 2),
            ("schedule", 2),
            ("расписан", 2),
            ("rejali", 2),
            ("daily", 1),
            ("ежеднев", 1),
            ("hisobot", 1),
            ("report", 1),
            ("отчёт", 1),
            ("отчет", 1),
            ("workflow", 2),
            ("oqim", 2),
            ("сценари", 2),
        ],
        task: true,
    },
    Topic {
        id: "check_ins",
        pages: &["tasks"],
        commands: &["task", "report"],
        words: &[
            ("topshiriq", 2),
            ("assignment", 2),
            ("check", 2),
            ("задани", 2),
            ("eslat", 1),
            ("remind", 2),
            ("напомин", 2),
            ("guruh", 1),
            ("group", 1),
            ("групп", 1),
        ],
        task: true,
    },
    Topic {
        id: "conversations",
        pages: &["tasks"],
        commands: &["mission"],
        words: &[
            ("suhbat", 3),
            ("conversation", 3),
            ("беседа", 3),
            ("переписк", 2),
            ("mission", 3),
        ],
        task: true,
    },
    Topic {
        id: "assistant",
        pages: &["assistant"],
        commands: &["help", "alias"],
        words: &[
            ("yordamchi", 3),
            ("assistant", 3),
            ("ассистент", 3),
            ("buyruq", 3),
            ("command", 3),
            ("команд", 3),
            ("shablon", 2),
            ("template", 2),
            ("шаблон", 2),
            ("excel", 2),
            ("word", 2),
            ("fayl", 1),
            ("file", 1),
            ("файл", 1),
            ("ctrl", 2),
            ("shortcut", 2),
            ("сочетани", 2),
        ],
        task: false,
    },
    Topic {
        id: "safety",
        pages: &["automation"],
        commands: &["pause", "resume", "stop"],
        words: &[
            ("pauza", 3),
            ("pause", 3),
            ("пауз", 3),
            ("to'xtat", 3),
            ("toxtat", 3),
            ("stop", 3),
            ("стоп", 3),
            ("останов", 3),
            ("favqulodda", 3),
            ("emergency", 3),
            ("аварийн", 3),
            ("davom", 2),
            ("resume", 2),
            ("продолж", 2),
            ("tray", 1),
            ("трей", 1),
        ],
        task: false,
    },
    Topic {
        id: "settings",
        pages: &["settings"],
        commands: &["settings"],
        words: &[
            ("sozlama", 2),
            ("setting", 2),
            ("настройк", 2),
            ("mavzu", 2),
            ("theme", 2),
            ("тема", 2),
            ("тему", 2),
            ("til", 2),
            ("language", 2),
            ("язык", 2),
            ("rang", 2),
            ("color", 2),
            ("colour", 2),
            ("цвет", 2),
            ("qorong'i", 2),
            ("dark", 2),
            ("тёмн", 2),
            ("темн", 2),
            ("avtostart", 2),
            ("autostart", 2),
            ("автозапуск", 2),
            ("bildirishnoma", 1),
            ("notification", 1),
            ("уведомлен", 1),
        ],
        task: false,
    },
    Topic {
        id: "status",
        pages: &["overview", "activity"],
        commands: &["status"],
        words: &[
            ("holat", 2),
            ("status", 2),
            ("статус", 2),
            ("faollik", 2),
            ("activity", 2),
            ("активност", 2),
            ("tarix", 1),
            ("history", 1),
            ("истори", 1),
            ("qo'ng'iroq", 2),
            ("bell", 2),
            ("колокол", 2),
        ],
        task: false,
    },
    Topic {
        id: "privacy",
        pages: &[],
        commands: &[],
        words: &[
            ("maxfiy", 3),
            ("privacy", 3),
            ("приватн", 3),
            ("xavfsiz", 2),
            ("security", 2),
            ("безопас", 2),
            ("ma'lumot", 1),
            ("data", 1),
            ("данны", 1),
            ("shifr", 2),
            ("encrypt", 2),
            ("шифр", 2),
            ("server", 1),
            ("сервер", 1),
        ],
        task: false,
    },
];

/// One section of a guide file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Section {
    pub(crate) id: &'static str,
    pub(crate) title: &'static str,
    pub(crate) body: &'static str,
}

fn file(language: &str) -> &'static str {
    match language {
        "uz" => UZ,
        "ru" => RU,
        _ => EN,
    }
}

/// The sections of one language's guide, in file order. HTML comments and
/// text before the first section are ignored.
pub(crate) fn sections(language: &str) -> Vec<Section> {
    let text = file(language);
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("\n## ") {
        let after = &rest[start + 4..];
        let line_end = after.find('\n').unwrap_or(after.len());
        let heading = &after[..line_end];
        let body_and_more = &after[line_end..];
        let body_end = body_and_more.find("\n## ").unwrap_or(body_and_more.len());
        if let Some((id, title)) = heading.split_once(':') {
            found.push(Section {
                id: id.trim(),
                title: title.trim(),
                body: body_and_more[..body_end].trim(),
            });
        }
        rest = body_and_more;
    }
    found
}

pub(crate) fn section(language: &str, id: &str) -> Option<Section> {
    sections(language).into_iter().find(|section| section.id == id)
}

/// Lowercase words with every apostrophe written as `'`.
fn words(text: &str) -> Vec<String> {
    let folded: String = text
        .to_lowercase()
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{02BB}' | '\u{02BC}' | '`' | '\u{00B4}' => '\'',
            'ё' => 'е',
            c if c.is_alphanumeric() || c == '\'' => c,
            _ => ' ',
        })
        .collect();
    folded.split_whitespace().map(|word| word.trim_matches('\'').to_owned()).collect()
}

fn stem_matches(word: &str, stem: &str) -> bool {
    let stem = stem.replace('ё', "е");
    if stem.contains(' ') {
        return false;
    }
    if stem.chars().count() <= 3 { word == stem } else { word.starts_with(&stem) }
}

fn score(topic: &Topic, words: &[String], phrase: &str) -> u32 {
    topic
        .words
        .iter()
        .filter(|(stem, _)| {
            if stem.contains(' ') {
                // Whole words only: "nima qila" must not match "nima qilay".
                format!(" {phrase} ").contains(&format!(" {} ", stem.replace('ё', "е")))
            } else {
                words.iter().any(|word| stem_matches(word, stem))
            }
        })
        .map(|(_, weight)| weight)
        .sum()
}

/// The topics a question is most likely about: at most two, best first. An
/// exact topic ID (as in `/help telegram`) always wins.
pub(crate) fn select(question: &str) -> Vec<&'static Topic> {
    let words = words(question);
    if let [only] = words.as_slice()
        && let Some(topic) = TOPICS.iter().find(|topic| topic.id == only.as_str())
    {
        return vec![topic];
    }
    let phrase = words.join(" ");
    let mut scored: Vec<(u32, usize)> = TOPICS
        .iter()
        .enumerate()
        .map(|(index, topic)| (score(topic, &words, &phrase), index))
        .filter(|(score, _)| *score >= MIN_SCORE)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let Some(&(best, _)) = scored.first() else {
        return Vec::new();
    };
    scored
        .into_iter()
        .filter(|(score, _)| *score * 2 >= best)
        .take(MAX_PICKED)
        .map(|(_, index)| &TOPICS[index])
        .collect()
}

/// The picked sections in the owner's language, for a prompt or a reply.
pub(crate) fn text_for(language: &str, topics: &[&Topic]) -> Option<String> {
    let parts: Vec<String> = topics
        .iter()
        .filter_map(|topic| section(language, topic.id).map(|section| (topic, section)))
        .map(|(topic, section)| {
            let mut part = format!("{}\n{}", section.title, section.body);
            if !topic.commands.is_empty() {
                // The canonical names: the AI may suggest only these.
                let names: Vec<String> =
                    topic.commands.iter().map(|name| format!("/{name}")).collect();
                part.push_str("\n(");
                part.push_str(&names.join(" "));
                part.push(')');
            }
            part
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// One line per topic, for the prompt: the AI knows what exists without
/// reading every section.
pub(crate) fn index() -> String {
    sections("en").iter().map(|section| section.title).collect::<Vec<_>>().join("; ")
}

/// Topic titles in the owner's language, for `/help`.
pub(crate) fn titles(language: &str) -> Vec<(&'static str, &'static str)> {
    sections(language).iter().map(|section| (section.id, section.title)).collect()
}

#[cfg(test)]
mod tests {
    use super::super::commands;
    use super::*;

    const LANGUAGES: [&str; 3] = ["en", "uz", "ru"];

    #[test]
    fn every_topic_has_one_section_in_every_language() {
        for language in LANGUAGES {
            let found = sections(language);
            let ids: Vec<&str> = found.iter().map(|section| section.id).collect();
            let expected: Vec<&str> = TOPICS.iter().map(|topic| topic.id).collect();
            assert_eq!(ids, expected, "{language}: sections must match TOPICS in order");
            for section in found {
                assert!(!section.title.is_empty(), "{language}/{}: empty title", section.id);
                assert!(
                    (100..=1_200).contains(&section.body.chars().count()),
                    "{language}/{}: keep a section between 100 and 1,200 characters",
                    section.id
                );
            }
        }
    }

    #[test]
    fn every_command_written_in_the_guide_exists() {
        for language in LANGUAGES {
            let text = file(language);
            for (index, _) in text.match_indices('/') {
                let before = text[..index].chars().next_back();
                if !before.is_none_or(|c| c.is_whitespace() || c == '(') {
                    continue;
                }
                let name: String =
                    text[index + 1..].chars().take_while(|c| c.is_alphanumeric()).collect();
                if name.is_empty() {
                    continue;
                }
                assert!(commands::find(&name).is_some(), "{language}: /{name} is not a command");
            }
        }
    }

    #[test]
    fn every_command_is_explained_by_a_topic() {
        for spec in commands::REGISTRY {
            assert!(
                TOPICS.iter().any(|topic| topic.commands.contains(&spec.name)),
                "/{} has no guide topic",
                spec.name
            );
        }
        for topic in TOPICS {
            for name in topic.commands {
                assert!(commands::find(name).is_some(), "{}: unknown command {name}", topic.id);
            }
        }
    }

    #[test]
    fn every_page_in_the_menu_is_explained() {
        let navigation = include_str!("../../../src/lib/navigation.ts");
        let pages: Vec<&str> = navigation
            .lines()
            .filter_map(|line| line.trim().strip_prefix("id: \""))
            .filter_map(|rest| rest.split('"').next())
            .filter(|id| *id != "developer-tools")
            .collect();
        assert!(pages.len() >= 10, "navigation.ts was not read: {pages:?}");
        for page in pages {
            assert!(
                TOPICS.iter().any(|topic| topic.pages.contains(&page)),
                "page {page} has no guide topic"
            );
        }
    }

    fn picked(question: &str) -> Vec<&'static str> {
        select(question).iter().map(|topic| topic.id).collect()
    }

    #[test]
    fn questions_find_their_topic_in_three_languages() {
        let cases = [
            ("Telegram akkauntni qanday ulayman?", "telegram"),
            ("How do I connect my Telegram account?", "telegram"),
            ("Как подключить аккаунт Telegram?", "telegram"),
            ("AI kalitni qayerga qo'shaman?", "ai_connections"),
            ("where do I add an API key", "ai_connections"),
            ("куда вставить API-ключ провайдера", "ai_connections"),
            ("avtomatik javobni qanday yoqaman", "auto_replies"),
            ("как включить автоответы", "auto_replies"),
            ("favqulodda to'xtatishni qanday bekor qilaman", "safety"),
            ("how do I pause everything", "safety"),
            ("mavzu rangini o'zgartirmoqchiman", "settings"),
            ("как сменить тему и язык", "settings"),
            ("Aziz bilan suhbat topshirig'ini qanday qilaman", "conversations"),
            ("напоминания группе о задании", "check_ins"),
            ("MAX botni ulash", "max"),
            ("ma'lumotlarim qayerga boradi, maxfiylik", "privacy"),
            ("qaror kerak bo'lsa mendan so'rasin", "decisions"),
            ("odam haqida eslatma qo'shish", "notes"),
            ("telegram", "telegram"),
            ("chatlarimni qanday ko'raman", "chats"),
            ("how do I reply to a message", "chats"),
            ("AI javob bermayapti, nima qilay?", "auto_replies"),
            ("Почему AI не отвечает в группе?", "chat_ai"),
            ("qanday qilib Telegramdan chiqaman", "telegram"),
            ("dastur nima qila oladi?", "start"),
            ("AI qaysi modelni ishlatyapti", "ai_connections"),
            ("Guruhdagi hammaga topshiriq ber", "check_ins"),
            ("avto rejimni Aziz uchun yoq", "chat_ai"),
            ("Как добавить второй аккаунт?", "telegram"),
        ];
        for (question, expected) in cases {
            let ids = picked(question);
            assert_eq!(ids.first().copied(), Some(expected), "{question:?} picked {ids:?}");
            assert!(ids.len() <= MAX_PICKED);
        }
    }

    #[test]
    fn unrelated_text_picks_nothing() {
        assert!(picked("bugun havo qanday?").is_empty());
        assert!(picked("write me a short poem about the sea").is_empty());
        assert!(picked("").is_empty());
    }

    #[test]
    fn apostrophes_and_case_are_folded() {
        assert_eq!(picked("TO\u{2018}XTAT"), vec!["safety"]);
        assert_eq!(picked("ТЁМНАЯ тема"), vec!["settings"]);
    }

    #[test]
    fn text_and_index_use_the_sections() {
        let telegram = select("telegram");
        let text = text_for("uz", &telegram).unwrap();
        assert!(text.starts_with("Telegram akkauntlarini ulash\n"));
        assert!(text_for("uz", &[]).is_none());
        assert!(index().contains("Connecting Telegram accounts"));
        assert_eq!(titles("ru").len(), TOPICS.len());
    }
}
