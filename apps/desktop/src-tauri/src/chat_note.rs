//! The note about a person (ADR-0030) with optional structured fields
//! (ADR-0039 amendment 1, B). Storage is unchanged: the fields are kept as
//! "Key: value" lines at the top of the same SQLCipher note, so automatic
//! replies, missions and the pages read it as before. A note without such
//! lines is plain free text, as all notes were before.

/// Free text limit (ADR-0030); the fields are counted separately.
pub(crate) const MAX_NOTE_TEXT_CHARS: usize = crate::telegram_auto_reply::MAX_CHAT_NOTE_CHARS;
const MAX_FIELD_CHARS: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoteField {
    Address,
    Language,
    Relationship,
    Birthday,
    Role,
}

pub(crate) const FIELDS: [NoteField; 5] = [
    NoteField::Address,
    NoteField::Language,
    NoteField::Relationship,
    NoteField::Birthday,
    NoteField::Role,
];

impl NoteField {
    /// The stored key, in English so the AI reads it the same in any language.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Address => "Address",
            Self::Language => "Language",
            Self::Relationship => "Relationship",
            Self::Birthday => "Birthday",
            Self::Role => "Role",
        }
    }

    pub(crate) fn label(self, language: &str) -> &'static str {
        match (self, language) {
            (Self::Address, "ru") => "Обращение",
            (Self::Address, "en") => "Address as",
            (Self::Address, _) => "Murojaat",
            (Self::Language, "ru") => "Язык",
            (Self::Language, "en") => "Language",
            (Self::Language, _) => "Til",
            (Self::Relationship, "ru") => "Кто это",
            (Self::Relationship, "en") => "Relationship",
            (Self::Relationship, _) => "Munosabat",
            (Self::Birthday, "ru") => "День рождения",
            (Self::Birthday, "en") => "Birthday",
            (Self::Birthday, _) => "Tug'ilgan kun",
            (Self::Role, "ru") => "Роль",
            (Self::Role, "en") => "Role",
            (Self::Role, _) => "Lavozim",
        }
    }

    /// The word for this field in a `/note` command (uz, ru, en).
    pub(crate) fn from_word(word: &str) -> Option<Self> {
        let word = word.trim_end_matches(':').to_lowercase().replace(['’', 'ʻ', '`'], "'");
        Some(match word.as_str() {
            "address" | "murojaat" | "обращение" => Self::Address,
            "language" | "til" | "язык" => Self::Language,
            "relationship" | "munosabat" | "кто" | "отношения" => Self::Relationship,
            "birthday" | "tug'ilgan" | "tugilgan" | "др" | "рождения" => Self::Birthday,
            "role" | "lavozim" | "rol" | "роль" => Self::Role,
            _ => return None,
        })
    }

    fn from_key(key: &str) -> Option<Self> {
        FIELDS.into_iter().find(|field| field.key().eq_ignore_ascii_case(key.trim()))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChatNote {
    /// In [`FIELDS`] order.
    fields: [Option<String>; 5],
    pub(crate) text: String,
}

fn index(field: NoteField) -> usize {
    FIELDS.iter().position(|known| *known == field).unwrap_or_default()
}

impl ChatNote {
    pub(crate) fn parse(stored: &str) -> Self {
        let stored = stored.replace("\r\n", "\n");
        let mut note = Self::default();
        let mut rest = stored.as_str();
        while let Some((line, after)) = rest.split_once('\n').or(Some((rest, ""))) {
            let Some((key, value)) = line.split_once(':') else { break };
            let Some(field) = NoteField::from_key(key) else { break };
            if value.trim().is_empty() {
                break;
            }
            note.fields[index(field)] = Some(value.trim().to_owned());
            rest = after;
            if after.is_empty() {
                break;
            }
        }
        if note.fields.iter().all(Option::is_none) {
            rest = stored.as_str();
        }
        note.text = rest.trim().to_owned();
        note
    }

    pub(crate) fn format(&self) -> String {
        let mut lines: Vec<String> = FIELDS
            .iter()
            .zip(&self.fields)
            .filter_map(|(field, value)| {
                value.as_ref().map(|value| format!("{}: {value}", field.key()))
            })
            .collect();
        if !self.text.is_empty() {
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.push(self.text.clone());
        }
        lines.join("\n")
    }

    #[cfg(test)]
    pub(crate) fn field(&self, field: NoteField) -> Option<&str> {
        self.fields[index(field)].as_deref()
    }

    pub(crate) fn set_field(&mut self, field: NoteField, value: Option<String>) {
        self.fields[index(field)] =
            value.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty());
    }

    pub(crate) fn append(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if self.text.is_empty() {
            self.text = text.to_owned();
        } else {
            self.text = format!("{}\n{text}", self.text);
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.text.is_empty() && self.fields.iter().all(Option::is_none)
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.text.chars().count() > MAX_NOTE_TEXT_CHARS {
            return Err(format!("the note must be at most {MAX_NOTE_TEXT_CHARS} characters"));
        }
        if self.text.chars().any(|character| character.is_control() && character != '\n') {
            return Err("the note contains control characters".to_owned());
        }
        for (field, value) in FIELDS.iter().zip(&self.fields) {
            let Some(value) = value else { continue };
            if value.chars().count() > MAX_FIELD_CHARS || value.chars().any(char::is_control) {
                return Err(format!(
                    "{} must be one line of at most {MAX_FIELD_CHARS} characters",
                    field.key()
                ));
            }
            if *field == NoteField::Birthday && !valid_birthday(value) {
                return Err("Birthday must look like 03-15, 15.03 or 1990-03-15".to_owned());
            }
        }
        Ok(())
    }

    /// For the owner: fields with labels, then the text.
    pub(crate) fn display(&self, language: &str) -> String {
        let mut lines: Vec<String> = FIELDS
            .iter()
            .zip(&self.fields)
            .filter_map(|(field, value)| {
                value.as_ref().map(|value| format!("{}: {value}", field.label(language)))
            })
            .collect();
        if !self.text.is_empty() {
            lines.push(self.text.clone());
        }
        lines.join("\n")
    }
}

fn valid_birthday(value: &str) -> bool {
    let numbers = |parts: &[&str], sizes: &[usize]| {
        parts.len() == sizes.len()
            && parts.iter().zip(sizes).all(|(part, size)| {
                part.len() <= *size && !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())
            })
    };
    let dashed: Vec<&str> = value.split('-').collect();
    let dotted: Vec<&str> = value.split('.').collect();
    let (month, day) = if numbers(&dashed, &[2, 2]) {
        (dashed[0], dashed[1])
    } else if numbers(&dashed, &[4, 2, 2]) {
        (dashed[1], dashed[2])
    } else if numbers(&dotted, &[2, 2]) || numbers(&dotted, &[2, 2, 4]) {
        (dotted[1], dotted[0])
    } else {
        return false;
    };
    let (month, day) = (month.parse::<u8>().unwrap_or(0), day.parse::<u8>().unwrap_or(0));
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// Words that suggest a sensitive category (health, religion, politics,
/// finances, sex life, ethnicity). The owner may still save such a note,
/// but is warned that it goes to the AI provider with every automatic reply.
const SENSITIVE: &[&str] = &[
    // health
    "kasal",
    "kasallik",
    "diabet",
    "saraton",
    "homilador",
    "operatsiya",
    "dori",
    "ruhiy",
    "болезн",
    "болеет",
    "диабет",
    "рак ",
    "беремен",
    "операци",
    "лекарств",
    "психиатр",
    "illness",
    "disease",
    "diabetes",
    "cancer",
    "pregnan",
    "surgery",
    "medication",
    "depression",
    "hiv",
    // religion
    "namoz",
    "musulmon",
    "xristian",
    "nasroniy",
    "dindor",
    "masjid",
    "religi",
    "религи",
    "мусульман",
    "христиан",
    "мечеть",
    "церк",
    "muslim",
    "christian",
    "church",
    "mosque",
    // politics
    "siyosiy",
    "partiya",
    "muxolif",
    "политик",
    "партия",
    "оппозици",
    "politic",
    "opposition",
    // finances
    "qarz",
    "kredit",
    "maosh",
    "oylik",
    "ipoteka",
    "долг",
    "кредит",
    "зарплат",
    "ипотек",
    "debt",
    "loan",
    "salary",
    "mortgage",
    // sex life, ethnicity
    "gey",
    "lesbian",
    "гей",
    "ориентаци",
    "orientation",
    "millati",
    "национальност",
    "ethnicity",
];

pub(crate) fn looks_sensitive(text: &str) -> bool {
    let text = format!("{} ", text.to_lowercase());
    SENSITIVE.iter().any(|word| text.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_notes_stay_plain() {
        let note = ChatNote::parse("Classmate\nlikes football");
        assert_eq!(note.text, "Classmate\nlikes football");
        assert_eq!(note.field(NoteField::Role), None);
        assert_eq!(note.format(), "Classmate\nlikes football");
        // A colon in free text is not a field.
        assert_eq!(ChatNote::parse("Note: call after 6").text, "Note: call after 6");
    }

    #[test]
    fn fields_round_trip_above_the_text() {
        let mut note = ChatNote::parse("Dizayner, rasmiy yozing");
        note.set_field(NoteField::Address, Some("siz".into()));
        note.set_field(NoteField::Birthday, Some("03-15".into()));
        let stored = note.format();
        assert_eq!(stored, "Address: siz\nBirthday: 03-15\n\nDizayner, rasmiy yozing");
        let again = ChatNote::parse(&stored);
        assert_eq!(again, note);
        assert_eq!(
            again.display("uz"),
            "Murojaat: siz\nTug'ilgan kun: 03-15\nDizayner, rasmiy yozing"
        );
        let only_fields = ChatNote::parse("Role: designer");
        assert_eq!(
            (only_fields.field(NoteField::Role), only_fields.text.as_str()),
            (Some("designer"), "")
        );
    }

    #[test]
    fn limits_and_birthdays_are_checked() {
        let mut note = ChatNote { text: "a".repeat(MAX_NOTE_TEXT_CHARS), ..ChatNote::default() };
        note.set_field(NoteField::Role, Some("r".repeat(60)));
        assert!(note.validate().is_ok());
        note.text.push('a');
        assert!(note.validate().is_err());
        for (value, ok) in [
            ("03-15", true),
            ("15.03", true),
            ("1990-03-15", true),
            ("13-01", false),
            ("soon", false),
        ] {
            let mut note = ChatNote::default();
            note.set_field(NoteField::Birthday, Some(value.into()));
            assert_eq!(note.validate().is_ok(), ok, "{value}");
        }
        let mut appended = ChatNote::parse("one");
        appended.append("two");
        assert_eq!(appended.text, "one\ntwo");
        assert_eq!(NoteField::from_word("Murojaat:"), Some(NoteField::Address));
    }

    #[test]
    fn sensitive_words_are_noticed() {
        assert!(looks_sensitive("Uning kreditlari bor"));
        assert!(looks_sensitive("болеет диабетом"));
        assert!(!looks_sensitive("Dizayner, siz deb murojaat qiling"));
    }
}
