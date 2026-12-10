use serde::{Deserialize, Deserializer, Serialize, Serializer};
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

use crate::{DomainError, DomainResult};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MessageBody(String);

impl MessageBody {
    pub fn new(value: impl Into<String>) -> DomainResult<Self> {
        let value = value.into();
        if value.is_empty() {
            return Err(DomainError::InvalidValue {
                kind: "message body",
                reason: "must not be empty",
            });
        }
        if value.chars().count() > 8_192 {
            return Err(DomainError::InvalidValue {
                kind: "message body",
                reason: "exceeds the 8192 character limit",
            });
        }
        if value.chars().any(|character| !Self::is_allowed_character(character)) {
            return Err(DomainError::InvalidValue {
                kind: "message body",
                reason: "must not contain control characters other than line breaks and tabs",
            });
        }
        Ok(Self(value))
    }

    /// Message text is multi-line: line feeds, carriage returns and tabs are
    /// content. Every other control character (NUL, ESC, …) is rejected.
    pub fn is_allowed_character(character: char) -> bool {
        !character.is_control() || matches!(character, '\n' | '\r' | '\t')
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Serialize for MessageBody {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for MessageBody {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DisplayName(String);

impl DisplayName {
    pub fn new(value: impl Into<String>) -> DomainResult<Self> {
        let value = value.into();
        if value.trim().is_empty() || value.chars().count() > 256 {
            return Err(DomainError::InvalidValue {
                kind: "display name",
                reason: "must be non-empty and at most 256 characters",
            });
        }
        if value.chars().any(char::is_control) {
            return Err(DomainError::InvalidValue {
                kind: "display name",
                reason: "must not contain control characters",
            });
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TimeZoneId(String);

impl TimeZoneId {
    pub fn new(value: impl Into<String>) -> DomainResult<Self> {
        let value = value.into();
        let segments = value.split('/').collect::<Vec<_>>();
        if segments.len() < 2
            || value.len() > 128
            || segments.iter().any(|segment| segment.is_empty())
            || value.chars().any(char::is_control)
        {
            return Err(DomainError::InvalidValue {
                kind: "IANA timezone identifier",
                reason: "must use a non-empty Area/Location form",
            });
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UtcTimestamp(String);

impl UtcTimestamp {
    pub fn parse(value: &str) -> DomainResult<Self> {
        let parsed = OffsetDateTime::parse(value, &Rfc3339).map_err(|_| {
            DomainError::InvalidValue { kind: "UTC timestamp", reason: "must be valid RFC3339" }
        })?;
        let normalized = parsed.to_offset(UtcOffset::UTC).format(&Rfc3339).map_err(|_| {
            DomainError::InvalidValue {
                kind: "UTC timestamp",
                reason: "could not be formatted as RFC3339",
            }
        })?;
        Ok(Self(normalized))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Serialize for UtcTimestamp {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for UtcTimestamp {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_is_normalized_to_utc() {
        let timestamp = UtcTimestamp::parse("2026-12-06T00:00:00+05:00").unwrap();

        assert_eq!(timestamp.as_str(), "2026-12-05T19:00:00Z");
    }

    #[test]
    fn message_body_rejects_control_characters() {
        assert!(MessageBody::new("hello\0world").is_err());
        assert!(MessageBody::new("hello\u{1b}[31mworld").is_err());
    }

    #[test]
    fn message_body_accepts_line_breaks_and_tabs() {
        let body = MessageBody::new("first line\nsecond\r\nthird\tcolumn").unwrap();
        assert_eq!(body.as_str(), "first line\nsecond\r\nthird\tcolumn");
    }
}
