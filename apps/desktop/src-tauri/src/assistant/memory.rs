//! What the assistant remembers between sessions (ADR-0039 amendment 1,
//! C2): the owner's aliases (`/alias boss = @Sardor`) and the person last
//! chosen for a typed name. Kept in the AI settings file next to the answer
//! list; never sent to an AI provider. A last choice only puts that person
//! first in the choice card: it never picks silently.

use serde::{Deserialize, Serialize};

use super::draft::Candidate;

pub(crate) const MAX_ALIASES: usize = 100;
pub(crate) const MAX_LAST_CHOICES: usize = 200;
const MAX_ALIAS_CHARS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Alias {
    pub(crate) name: String,
    pub(crate) id: i64,
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) group: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LastChoice {
    pub(crate) query: String,
    pub(crate) id: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AssistantMemory {
    #[serde(default)]
    pub(crate) aliases: Vec<Alias>,
    #[serde(default)]
    pub(crate) last_choices: Vec<LastChoice>,
}

/// How names are compared: no `@`, lower case, `_` as a space, single spaces.
pub(crate) fn key(text: &str) -> String {
    text.trim()
        .trim_start_matches('@')
        .to_lowercase()
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// One word of letters, digits, `_` or `-`, up to 32 characters.
pub(crate) fn valid_alias_name(name: &str) -> bool {
    let name = name.trim_start_matches('@');
    !name.is_empty()
        && name.chars().count() <= MAX_ALIAS_CHARS
        && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

impl AssistantMemory {
    pub(crate) fn alias(&self, query: &str) -> Option<&Alias> {
        let wanted = key(query);
        self.aliases.iter().find(|alias| key(&alias.name) == wanted)
    }

    pub(crate) fn last_choice(&self, query: &str) -> Option<i64> {
        let wanted = key(query);
        self.last_choices.iter().find(|choice| choice.query == wanted).map(|choice| choice.id)
    }

    /// The aliases with `alias` added or replaced.
    pub(crate) fn with_alias(&self, alias: Alias) -> Result<Vec<Alias>, String> {
        if !valid_alias_name(&alias.name) {
            return Err("an alias is one word of letters or digits, up to 32 characters".to_owned());
        }
        let name = key(&alias.name);
        let mut aliases: Vec<Alias> =
            self.aliases.iter().filter(|known| key(&known.name) != name).cloned().collect();
        if aliases.len() >= MAX_ALIASES {
            return Err(format!("at most {MAX_ALIASES} aliases can be kept"));
        }
        aliases.push(Alias { name: alias.name.trim_start_matches('@').to_owned(), ..alias });
        Ok(aliases)
    }

    pub(crate) fn without_alias(&self, name: &str) -> Vec<Alias> {
        let name = key(name);
        self.aliases.iter().filter(|alias| key(&alias.name) != name).cloned().collect()
    }

    /// Remembers that `query` meant `id` this time; newest first.
    pub(crate) fn remember(&mut self, query: &str, id: i64) {
        let query = key(query);
        if query.is_empty() {
            return;
        }
        self.last_choices.retain(|choice| choice.query != query);
        self.last_choices.insert(0, LastChoice { query, id });
        self.last_choices.truncate(MAX_LAST_CHOICES);
    }
}

/// Puts the remembered candidate first; everyone stays in the card.
pub(crate) fn prefer(candidates: &mut [Candidate], id: Option<i64>) {
    if let Some(at) = id.and_then(|id| candidates.iter().position(|c| c.id == id)) {
        candidates[..=at].rotate_right(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(id: i64) -> Candidate {
        Candidate { id, name: format!("P{id}"), username: None, last_message_ms: None }
    }

    #[test]
    fn aliases_are_validated_and_replaced() {
        let memory = AssistantMemory::default();
        let aliases = memory
            .with_alias(Alias { name: "@Boss".into(), id: 5, title: "Sardor".into(), group: false })
            .unwrap();
        let memory = AssistantMemory { aliases, ..AssistantMemory::default() };
        assert_eq!(memory.alias("boss").map(|alias| alias.id), Some(5));
        assert_eq!(memory.alias("@BOSS").map(|alias| alias.title.as_str()), Some("Sardor"));
        let replaced = memory
            .with_alias(Alias { name: "boss".into(), id: 6, title: "Aziz".into(), group: false })
            .unwrap();
        assert_eq!(replaced.len(), 1);
        assert_eq!(replaced[0].id, 6);
        assert!(memory.without_alias("Boss").is_empty());
        assert!(
            memory
                .with_alias(Alias {
                    name: "two words".into(),
                    id: 1,
                    title: String::new(),
                    group: false
                })
                .is_err()
        );
    }

    #[test]
    fn last_choice_only_reorders() {
        let mut memory = AssistantMemory::default();
        memory.remember("Aziz", 3);
        memory.remember("aziz", 2);
        assert_eq!(memory.last_choice("@AZIZ"), Some(2));
        assert_eq!(memory.last_choices.len(), 1);
        let mut candidates = vec![candidate(1), candidate(2), candidate(3)];
        prefer(&mut candidates, memory.last_choice("aziz"));
        assert_eq!(candidates.iter().map(|c| c.id).collect::<Vec<_>>(), [2, 1, 3]);
        prefer(&mut candidates, Some(99));
        assert_eq!(candidates.len(), 3);
        assert_eq!(key("  @Aziz_Karimov "), "aziz karimov");
    }
}
