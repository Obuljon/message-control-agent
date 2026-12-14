//! The `@` people picker and known names (ADR-0039 amendment 1, C1-C2).
//! A pick, an alias or the last choice is resolved in Rust; the AI only sees
//! the inserted `@token` text, never an ID.

use serde::Serialize;
use tauri::{AppHandle, Manager};
use wall_e_core::models::ChatKind;

use super::draft::Candidate;
use super::memory::{AssistantMemory, key};
use super::{
    Assistant, AssistantView, ClientInfo, apply_client, card, handle, owner_id, ready_account, view,
};
use crate::AppRuntime;

/// Chats offered for one `@` query.
const MAX_PICK_OPTIONS: usize = 8;
/// Picks kept per conversation.
const MAX_PICKS: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct PickOption {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) username: Option<String>,
    pub(crate) last_message_ms: Option<i64>,
    pub(crate) group: bool,
}

/// A chat the owner picked with `@`; `token` is the text in the message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Pick {
    pub(crate) token: String,
    #[serde(flatten)]
    pub(crate) option: PickOption,
}

/// The text inserted for a pick: `@username`, or the name joined with `_`.
pub(crate) fn token_for(option: &PickOption, picks: &[Pick]) -> String {
    if let Some(known) = picks.iter().find(|pick| pick.option.id == option.id) {
        return known.token.clone();
    }
    let base = match &option.username {
        Some(username) => format!("@{username}"),
        None => {
            let name: String = option
                .name
                .split_whitespace()
                .map(|word| word.chars().filter(|c| c.is_alphanumeric()).collect::<String>())
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
                .join("_");
            format!("@{}", if name.is_empty() { "chat".to_owned() } else { name })
        }
    };
    let taken = |token: &str| picks.iter().any(|pick| key(&pick.token) == key(token));
    if !taken(&base) {
        return base;
    }
    (2..).map(|n| format!("{base}_{n}")).find(|token| !taken(token)).unwrap_or(base)
}

/// Names the owner made unambiguous: this conversation's picks, then the
/// saved aliases, then the last choice for a name (order only).
#[derive(Debug, Clone, Default)]
pub(crate) struct Known {
    pub(crate) picks: Vec<Pick>,
    pub(crate) memory: AssistantMemory,
}

impl Known {
    fn find(&self, query: &str, group: bool) -> Option<(i64, String)> {
        let wanted = key(query);
        if wanted.is_empty() {
            return None;
        }
        let picked = self.picks.iter().find(|pick| {
            pick.option.group == group
                && (key(&pick.token) == wanted
                    || key(&pick.option.name) == wanted
                    || pick.option.username.as_deref().is_some_and(|name| key(name) == wanted))
        });
        if let Some(pick) = picked {
            return Some((pick.option.id, pick.option.name.clone()));
        }
        self.memory
            .alias(query)
            .filter(|alias| alias.group == group)
            .map(|alias| (alias.id, alias.title.clone()))
    }

    pub(crate) fn person(&self, query: &str) -> Option<(i64, String)> {
        self.find(query, false)
    }

    pub(crate) fn group(&self, query: &str) -> Option<(i64, String)> {
        self.find(query, true)
    }

    pub(crate) fn last(&self, query: &str) -> Option<i64> {
        self.memory.last_choice(query)
    }
}

pub(crate) fn memory(app: &AppHandle) -> AssistantMemory {
    crate::ai_runtime(&app.state::<std::sync::Mutex<AppRuntime>>())
        .ok()
        .and_then(|ai| ai.lock().ok().map(|runtime| runtime.store.assistant.clone()))
        .unwrap_or_default()
}

pub(crate) fn known(app: &AppHandle) -> Known {
    let picks =
        app.state::<Assistant>().lock().map(|session| session.picks.clone()).unwrap_or_default();
    Known { picks, memory: memory(app) }
}

/// Saves `query` → `id` as the last choice (best effort).
pub(crate) fn remember_choice(app: &AppHandle, query: &str, id: i64) {
    let Ok(ai) = crate::ai_runtime(&app.state::<std::sync::Mutex<AppRuntime>>()) else { return };
    let Ok(mut runtime) = ai.lock() else { return };
    let mut memory = runtime.store.assistant.clone();
    memory.remember(query, id);
    if memory != runtime.store.assistant {
        let _ = runtime.set_assistant_memory(memory);
    }
}

/// Chats and groups for the `@` list. What is offered is kept, so a pick
/// can only be one of them.
pub(crate) async fn search(app: &AppHandle, query: String) -> Result<Vec<PickOption>, String> {
    let account = ready_account(app).ok_or_else(|| "Telegram is not connected".to_owned())?;
    let handle = handle(app)?;
    let query = query.trim().trim_start_matches('@').to_owned();
    if query.chars().count() > 64 {
        return Err("the name is too long".to_owned());
    }
    let chats = if query.is_empty() {
        handle.list_chats(&account).await
    } else {
        handle.search_chats(&account, &query).await
    }
    .map_err(crate::map_telegram_transport_error)?;
    let me = owner_id(app, &account).await;
    let mut found: Vec<PickOption> = Vec::new();
    for chat in chats {
        if found.len() >= MAX_PICK_OPTIONS {
            break;
        }
        let Ok(id) = chat.remote_chat_id.as_str().parse::<i64>() else { continue };
        if found.iter().any(|known| known.id == id) {
            continue;
        }
        match chat.kind {
            ChatKind::Direct => {
                if id <= 0
                    || Some(id) == me
                    || !handle
                        .is_private_chat_with_person(&account, &chat.remote_chat_id)
                        .await
                        .unwrap_or(false)
                {
                    continue;
                }
                let candidate: Candidate =
                    card(app, &account, id, chat.title.as_str().to_owned()).await;
                found.push(PickOption {
                    id,
                    name: candidate.name,
                    username: candidate.username,
                    last_message_ms: candidate.last_message_ms,
                    group: false,
                });
            }
            ChatKind::Group => found.push(PickOption {
                id,
                name: chat.title.as_str().to_owned(),
                username: None,
                last_message_ms: None,
                group: true,
            }),
            _ => {}
        }
    }
    app.state::<Assistant>().lock()?.offered_picks = found.clone();
    Ok(found)
}

pub(crate) async fn pick(
    app: &AppHandle,
    client: ClientInfo,
    id: i64,
) -> Result<AssistantView, String> {
    let assistant = app.state::<Assistant>();
    let mut session = assistant.lock()?;
    apply_client(&mut session, &client);
    let option = session
        .offered_picks
        .iter()
        .find(|option| option.id == id)
        .cloned()
        .ok_or_else(|| "this choice is not available".to_owned())?;
    if !session.picks.iter().any(|pick| pick.option.id == id) {
        if session.picks.len() >= MAX_PICKS {
            session.picks.remove(0);
        }
        let token = token_for(&option, &session.picks);
        session.picks.push(Pick { token, option });
    }
    Ok(view(app, &assistant, &mut session))
}

pub(crate) async fn unpick(
    app: &AppHandle,
    client: ClientInfo,
    token: String,
) -> Result<AssistantView, String> {
    let assistant = app.state::<Assistant>();
    let mut session = assistant.lock()?;
    apply_client(&mut session, &client);
    session.picks.retain(|pick| pick.token != token);
    Ok(view(app, &assistant, &mut session))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::memory::Alias;

    fn option(id: i64, name: &str, username: Option<&str>, group: bool) -> PickOption {
        PickOption {
            id,
            name: name.to_owned(),
            username: username.map(str::to_owned),
            last_message_ms: None,
            group,
        }
    }

    #[test]
    fn tokens_are_readable_and_unique() {
        let aziz = option(1, "Aziz Karimov", None, false);
        assert_eq!(token_for(&aziz, &[]), "@Aziz_Karimov");
        assert_eq!(token_for(&option(2, "Sardor", Some("sardor_a"), false), &[]), "@sardor_a");
        let picks = vec![Pick { token: "@Aziz_Karimov".into(), option: aziz.clone() }];
        assert_eq!(token_for(&aziz, &picks), "@Aziz_Karimov");
        assert_eq!(token_for(&option(3, "Aziz Karimov", None, false), &picks), "@Aziz_Karimov_2");
        assert_eq!(token_for(&option(4, "😀", None, true), &[]), "@chat");
    }

    #[test]
    fn picks_and_aliases_resolve_without_search() {
        let known = Known {
            picks: vec![
                Pick {
                    token: "@Aziz_Karimov".into(),
                    option: option(1, "Aziz Karimov", None, false),
                },
                Pick { token: "@Sales".into(), option: option(-100, "Sales", None, true) },
            ],
            memory: AssistantMemory {
                aliases: vec![Alias {
                    name: "boss".into(),
                    id: 7,
                    title: "Sardor".into(),
                    group: false,
                }],
                last_choices: Vec::new(),
            },
        };
        assert_eq!(known.person("@Aziz_Karimov"), Some((1, "Aziz Karimov".to_owned())));
        assert_eq!(known.person("aziz karimov"), Some((1, "Aziz Karimov".to_owned())));
        assert_eq!(known.person("Boss"), Some((7, "Sardor".to_owned())));
        assert_eq!(known.group("@sales"), Some((-100, "Sales".to_owned())));
        // A group pick never stands for a person, and the other way round.
        assert_eq!(known.person("@Sales"), None);
        assert_eq!(known.group("boss"), None);
        assert_eq!(known.person("Aziz"), None);
    }
}
