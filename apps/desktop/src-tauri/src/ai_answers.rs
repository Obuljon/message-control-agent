//! The owner's answer list (ADR-0029): questions people often ask, each with
//! the owner's standard answer. It is reference knowledge for Telegram
//! automatic replies only: the AI may phrase a reply from it, but it never
//! widens who is answered, when, or how often (ADR-0027 still decides that).

use serde::{Deserialize, Serialize};

pub(crate) const MAX_ANSWER_ENTRIES: usize = 100;
pub(crate) const MAX_QUESTION_CHARS: usize = 300;
pub(crate) const MAX_ANSWER_CHARS: usize = 1_500;
/// Whole-list budget, so the list plus the chat context stays well under the
/// adapter's 64,000-character request limit.
pub(crate) const MAX_ANSWER_LIST_CHARS: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AnswerEntry {
    pub(crate) question: String,
    pub(crate) answer: String,
}

fn clean(value: &str, max: usize, field: &str, index: usize) -> Result<String, String> {
    let value = value.replace("\r\n", "\n");
    let value = value.trim();
    if value.is_empty() {
        return Err(format!("entry {}: the {field} is empty", index + 1));
    }
    if value.chars().any(|character| character.is_control() && character != '\n') {
        return Err(format!("entry {}: the {field} contains control characters", index + 1));
    }
    if value.chars().count() > max {
        return Err(format!("entry {}: the {field} must be at most {max} characters", index + 1));
    }
    Ok(value.to_owned())
}

/// Trims and checks every entry; the whole list is rejected on any problem so
/// a save never stores half of what the owner wrote.
pub(crate) fn validate_answers(entries: Vec<AnswerEntry>) -> Result<Vec<AnswerEntry>, String> {
    if entries.len() > MAX_ANSWER_ENTRIES {
        return Err(format!("the list can hold at most {MAX_ANSWER_ENTRIES} answers"));
    }
    let mut total = 0;
    let mut cleaned = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let question = clean(&entry.question, MAX_QUESTION_CHARS, "question", index)?;
        let answer = clean(&entry.answer, MAX_ANSWER_CHARS, "answer", index)?;
        total += question.chars().count() + answer.chars().count();
        cleaned.push(AnswerEntry { question, answer });
    }
    if total > MAX_ANSWER_LIST_CHARS {
        return Err(format!("the whole list must be at most {MAX_ANSWER_LIST_CHARS} characters"));
    }
    Ok(cleaned)
}

/// The system-prompt section for automatic replies, or `None` when the list
/// is empty (the prompt is then exactly what it was before ADR-0029).
pub(crate) fn answer_list_instructions(entries: &[AnswerEntry]) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let mut text = String::from(
        "\n\nThe owner's answer list. Each item is a question people often ask and the owner's \
standard answer. When the other person asks something an item covers, even in other words or \
another language, base the reply on that answer: keep its facts exactly (numbers, prices, \
addresses, times), and write it naturally in the conversation's language. Do not invent facts \
about the owner (prices, addresses, times, offers) that the list does not give; general knowledge \
questions are answered as described above. The list does not change any other rule above.",
    );
    for (index, entry) in entries.iter().enumerate() {
        text.push_str(&format!("\n[{}] Q: {}\n    A: {}", index + 1, entry.question, entry.answer));
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(question: &str, answer: &str) -> AnswerEntry {
        AnswerEntry { question: question.to_owned(), answer: answer.to_owned() }
    }

    #[test]
    fn entries_are_trimmed_and_checked() {
        let cleaned =
            validate_answers(vec![entry("  Narxi qancha? ", " 100 000 so'm\r\nkuniga ")]).unwrap();
        assert_eq!(cleaned, vec![entry("Narxi qancha?", "100 000 so'm\nkuniga")]);
        assert!(validate_answers(vec![entry("   ", "x")]).unwrap_err().contains("entry 1"));
        assert!(validate_answers(vec![entry("q", "a\u{0007}")]).is_err());
        assert!(validate_answers(vec![entry(&"q".repeat(MAX_QUESTION_CHARS + 1), "a")]).is_err());
        assert!(validate_answers(vec![entry("q", &"a".repeat(MAX_ANSWER_CHARS + 1))]).is_err());
        assert!(validate_answers(vec![entry("q", "a"); MAX_ANSWER_ENTRIES + 1]).is_err());
        let large = vec![entry("q", &"a".repeat(MAX_ANSWER_CHARS)); 14];
        assert!(validate_answers(large).unwrap_err().contains("whole list"));
        assert_eq!(validate_answers(Vec::new()).unwrap(), Vec::new());
    }

    #[test]
    fn instructions_list_every_answer_and_are_absent_when_empty() {
        assert_eq!(answer_list_instructions(&[]), None);
        let text = answer_list_instructions(&[
            entry("Narxi qancha?", "100 000 so'm"),
            entry("Manzil?", "Toshkent, Chilonzor"),
        ])
        .unwrap();
        assert!(text.contains("[1] Q: Narxi qancha?\n    A: 100 000 so'm"));
        assert!(text.contains("[2] Q: Manzil?\n    A: Toshkent, Chilonzor"));
        assert!(text.contains("Do not invent facts"));
    }
}
