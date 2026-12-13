//! Telegram adapter contracts with an injected, mock-first transport.
//!
//! The native transport is feature-gated and remains unregistered by the
//! desktop composition layer until native build and security gates pass.
//! Keeping the boundary here prevents TDLib, credentials and account-specific
//! protocol details from leaking into the runtime or desktop layers.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;
use thiserror::Error;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use wall_e_core::events::{InboundEvent, SyncCursor};
use wall_e_core::ids::{AccountId, Cursor, RemoteId, StreamId};
use wall_e_core::models::{ChatKind, Platform, RemoteTarget};
use wall_e_core::value_objects::{DisplayName, MessageBody, UtcTimestamp};
use wall_e_core::{CredentialKey, CredentialStore, SecretValue};
use wall_e_runtime::{
    AdapterCapabilities, AdapterError, AuthorizedSend, ConnectionState, IncomingUpdate,
    MessengerAdapter, SendReceipt,
};

#[cfg(feature = "native-tdlib")]
mod native;

#[cfg(feature = "native-tdlib")]
pub use native::{
    NativeClientVerification, NativeInitializationDiagnostics, NativeTdJsonTransport,
    NativeTdJsonTransportConfig, NativeTransportError,
};

const MAX_TELEGRAM_TEXT_CHARS: usize = 4_096;
const TELEGRAM_UPDATE_STREAM: &str = "telegram:updates";

/// TDLib authorization states relevant to the adapter boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelegramAuthState {
    WaitTdlibParameters,
    WaitEncryptionKey,
    WaitPhoneNumber,
    WaitCode,
    WaitPassword,
    WaitEmailAddress,
    WaitEmailCode,
    WaitOtherDeviceConfirmation,
    WaitRegistration,
    WaitPremiumPurchase,
    Ready,
    LoggingOut,
    Closing,
    Closed,
    Failed,
}

/// Connection state reported by TDLib's `updateConnectionState` updates.
/// TDLib remains responsible for the actual network connection and retry
/// policy; WALL-E only observes this state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelegramConnectionState {
    Disconnected,
    WaitingForNetwork,
    ConnectingToProxy,
    Connecting,
    Updating,
    Ready,
}

impl TelegramAuthState {
    pub fn requires_user_input(self) -> bool {
        matches!(
            self,
            Self::WaitPhoneNumber
                | Self::WaitCode
                | Self::WaitPassword
                | Self::WaitEmailAddress
                | Self::WaitEmailCode
                | Self::WaitOtherDeviceConfirmation
                | Self::WaitRegistration
                | Self::WaitPremiumPurchase
        )
    }
}

/// Verified authorization state returned by a Telegram transport. The QR link
/// is present only for TDLib's `authorizationStateWaitOtherDeviceConfirmation`
/// state and is never logged or persisted by the adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramAuthorizationSnapshot {
    pub state: TelegramAuthState,
    pub qr_link: Option<String>,
    pub connection_state: TelegramConnectionState,
}

impl TelegramAuthorizationSnapshot {
    pub fn new(state: TelegramAuthState) -> Self {
        Self { state, qr_link: None, connection_state: TelegramConnectionState::Disconnected }
    }
}

/// Minimal normalized identity returned by TDLib `getMe`. This model is
/// intentionally separate from TDLib JSON and contains no session material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramAccountInfo {
    pub user_id: RemoteId,
    pub first_name: String,
    pub last_name: Option<String>,
    pub username: Option<String>,
    pub phone_number: Option<String>,
    pub is_premium: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TelegramAccountSettings {
    pub api_id: i32,
}

impl TelegramAccountSettings {
    pub fn validate(self) -> Result<Self, TelegramTransportError> {
        if self.api_id <= 0 {
            return Err(TelegramTransportError::InvalidResponse);
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelegramChat {
    pub remote_chat_id: RemoteId,
    pub title: DisplayName,
    pub kind: ChatKind,
    pub unread_count: u32,
    /// The chat's profile photo ("cover"), when it has one.
    pub photo: Option<TelegramChatPhoto>,
}

/// A chat profile photo. Only the small (160px) version is ever downloaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TelegramChatPhoto {
    /// Session-scoped TDLib file ID of the small photo. Never sent to the UI.
    #[serde(skip)]
    pub small_file_id: i64,
    /// Stable remote identifier of the photo; changes when the photo changes.
    pub unique_id: Option<String>,
    pub minithumbnail: Option<TelegramMinithumbnail>,
}

/// Upper bound for a downloaded small chat photo (normally a few KiB).
pub const MAX_CHAT_PHOTO_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelegramMessageKind {
    Text,
    Photo,
    Document,
    Voice,
    Audio,
    Video,
    VideoNote,
    Animation,
    Sticker,
    Unsupported,
}

/// A TDLib file reference. Only the opaque, session-scoped file ID and sizes
/// are carried; local paths stay inside the transport.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TelegramMediaFile {
    pub file_id: i64,
    pub size_bytes: Option<u64>,
}

/// TDLib's inline thumbnail: a tiny JPEG (about 40px) delivered with the
/// message itself, so it needs no file download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TelegramMinithumbnail {
    pub width: u32,
    pub height: u32,
    pub jpeg_base64: String,
}

/// Typed, untrusted media metadata. Every field is optional: a malformed or
/// unexpected media payload degrades to a labeled placeholder and never fails
/// the message or its history page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TelegramMedia {
    pub file: Option<TelegramMediaFile>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_seconds: Option<u32>,
    pub mime_type: Option<String>,
    pub title: Option<String>,
    pub performer: Option<String>,
    pub minithumbnail: Option<TelegramMinithumbnail>,
    /// Voice-note amplitude samples in 0..=31, decoded from TDLib's packed
    /// 5-bit waveform.
    pub waveform: Option<Vec<u8>>,
    /// Whether `text` is the sender's caption rather than a placeholder.
    pub has_caption: bool,
}

/// Who a message mentions: users mentioned by name (their IDs) and
/// `@username` mentions (lowercase, without `@`). Bounded; used only to tell
/// whether the owner was addressed in a group (ADR-0032).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TelegramMentions {
    pub user_ids: Vec<i64>,
    pub usernames: Vec<String>,
}

impl TelegramMentions {
    /// Whether the message mentions this user, by ID or by username.
    pub fn includes(&self, user_id: i64, username: Option<&str>) -> bool {
        self.user_ids.contains(&user_id)
            || username.is_some_and(|username| {
                let username = username.trim_start_matches('@');
                self.usernames.iter().any(|mention| mention.eq_ignore_ascii_case(username))
            })
    }
}

/// The owner's own role in a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TelegramChatRole {
    Owner,
    Administrator,
    Member,
    /// Restricted, left, banned or unknown.
    Other,
}

impl TelegramChatRole {
    pub fn is_owner_or_admin(self) -> bool {
        matches!(self, Self::Owner | Self::Administrator)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelegramMessage {
    pub message_id: RemoteId,
    pub chat_id: RemoteId,
    pub sender_id: RemoteId,
    pub text: MessageBody,
    pub timestamp_ms: i64,
    pub outgoing: bool,
    pub kind: TelegramMessageKind,
    pub media_name: Option<String>,
    pub media: Option<TelegramMedia>,
    pub reply_to_message_id: Option<RemoteId>,
    pub mentions: TelegramMentions,
}

/// A member of a group (ADR-0037).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TelegramChatMember {
    pub user_id: i64,
    pub name: String,
    pub is_bot: bool,
    /// The group's owner or an administrator.
    pub is_admin: bool,
}

/// What a choice card shows about a chat (ADR-0038): the person's public
/// username, if any, and when the last message in the chat was sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TelegramContactCard {
    pub username: Option<String>,
    pub last_message_ms: Option<i64>,
}

/// A mention of a user by ID inside a text. `offset` and `length` count
/// UTF-16 code units, as Telegram does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TelegramMentionSpan {
    pub offset: u32,
    pub length: u32,
    pub user_id: i64,
}

/// A piece of a message built with mentions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TelegramTextPart<'a> {
    Text(&'a str),
    /// Shown as `name`, linked to the user so they are notified even without
    /// a username.
    Mention {
        user_id: i64,
        name: &'a str,
    },
}

/// Joins `parts` into one text and the mention spans Telegram needs.
pub fn text_with_mentions(parts: &[TelegramTextPart<'_>]) -> (String, Vec<TelegramMentionSpan>) {
    let mut text = String::new();
    let mut spans = Vec::new();
    let mut offset: u32 = 0;
    for part in parts {
        let (piece, user_id) = match part {
            TelegramTextPart::Text(piece) => (*piece, None),
            TelegramTextPart::Mention { user_id, name } => (*name, Some(*user_id)),
        };
        let length = u32::try_from(piece.encode_utf16().count()).unwrap_or(u32::MAX);
        if let Some(user_id) = user_id
            && length > 0
        {
            spans.push(TelegramMentionSpan { offset, length, user_id });
        }
        text.push_str(piece);
        offset = offset.saturating_add(length);
    }
    (text, spans)
}

/// A person the owner is notified at: their own Saved Messages, a username or
/// a numeric user ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TelegramNotifyTarget {
    SavedMessages,
    Username(String),
    UserId(i64),
}

impl TelegramNotifyTarget {
    /// Parses `me` (Saved Messages), `@username` or a positive user ID.
    pub fn parse(value: &str) -> Result<Self, TelegramTransportError> {
        let value = value.trim();
        if value.eq_ignore_ascii_case("me") || value.eq_ignore_ascii_case("saved") {
            return Ok(Self::SavedMessages);
        }
        if let Some(name) = value.strip_prefix('@') {
            let valid = (5..=32).contains(&name.len())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && name.starts_with(|c: char| c.is_ascii_alphabetic());
            return if valid {
                Ok(Self::Username(name.to_owned()))
            } else {
                Err(TelegramTransportError::InvalidResponse)
            };
        }
        match value.parse::<i64>() {
            Ok(id) if id > 0 => Ok(Self::UserId(id)),
            _ => Err(TelegramTransportError::InvalidResponse),
        }
    }
}

/// Upper bound for photos, voice notes and audio fetched for inline display.
pub const MAX_INLINE_MEDIA_BYTES: u64 = 20 * 1024 * 1024;
/// Upper bound for documents saved to a user-selected file.
pub const MAX_DOCUMENT_BYTES: u64 = 50 * 1024 * 1024;

/// How downloaded media may be used. Video kinds are not downloadable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelegramMediaUse {
    /// Photo, voice note or audio shown inside the chat.
    Inline,
    /// Document saved to a file the user chose.
    Document,
}

/// A validated plan to download one message's file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelegramMediaPlan {
    pub kind: TelegramMessageKind,
    pub file_id: i64,
    pub max_bytes: u64,
    pub declared_mime_type: Option<String>,
    pub file_name: Option<String>,
}

/// Downloaded media bytes. The content is untrusted remote data and must never
/// reach the AI provider engine, automation or outbound paths.
#[derive(Clone, PartialEq, Eq)]
pub struct TelegramMediaContent {
    pub kind: TelegramMessageKind,
    pub mime_type: String,
    pub file_name: Option<String>,
    pub bytes: Vec<u8>,
}

impl std::fmt::Debug for TelegramMediaContent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TelegramMediaContent")
            .field("kind", &self.kind)
            .field("mime_type", &self.mime_type)
            .field("byte_len", &self.bytes.len())
            .finish()
    }
}

/// Decides whether a message's file may be downloaded for `usage`, and with
/// which size limit. Only photos, voice notes and audio are inline media;
/// only documents can be saved. Video, GIFs and stickers are refused.
pub fn plan_media_download(
    message: &TelegramMessage,
    usage: TelegramMediaUse,
) -> Result<TelegramMediaPlan, TelegramTransportError> {
    let allowed = match usage {
        TelegramMediaUse::Inline => matches!(
            message.kind,
            TelegramMessageKind::Photo | TelegramMessageKind::Voice | TelegramMessageKind::Audio
        ),
        TelegramMediaUse::Document => message.kind == TelegramMessageKind::Document,
    };
    if !allowed {
        return Err(TelegramTransportError::MediaUnavailable);
    }
    let media = message.media.as_ref().ok_or(TelegramTransportError::MediaUnavailable)?;
    let file = media.file.as_ref().ok_or(TelegramTransportError::MediaUnavailable)?;
    let max_bytes = match usage {
        TelegramMediaUse::Inline => MAX_INLINE_MEDIA_BYTES,
        TelegramMediaUse::Document => MAX_DOCUMENT_BYTES,
    };
    if file.size_bytes.is_some_and(|size| size > max_bytes) {
        return Err(TelegramTransportError::MediaTooLarge);
    }
    Ok(TelegramMediaPlan {
        kind: message.kind,
        file_id: file.file_id,
        max_bytes,
        declared_mime_type: media.mime_type.clone(),
        file_name: message.media_name.clone(),
    })
}

/// Downloads the planned file and assigns a content type. Photos must be a
/// recognised image format and audio must declare an audio MIME type; any
/// other payload is refused rather than handed to the webview.
pub async fn download_planned_media<T: TelegramTransport + ?Sized>(
    transport: &T,
    account_id: &AccountId,
    plan: &TelegramMediaPlan,
) -> Result<TelegramMediaContent, TelegramTransportError> {
    let bytes = transport.download_file(account_id, plan.file_id, plan.max_bytes).await?;
    if bytes.is_empty() {
        return Err(TelegramTransportError::MediaUnavailable);
    }
    if bytes.len() as u64 > plan.max_bytes {
        return Err(TelegramTransportError::MediaTooLarge);
    }
    let mime_type = match plan.kind {
        TelegramMessageKind::Photo => {
            sniff_image_mime(&bytes).ok_or(TelegramTransportError::MediaUnavailable)?.to_owned()
        }
        TelegramMessageKind::Voice | TelegramMessageKind::Audio => {
            audio_mime(plan.declared_mime_type.as_deref(), plan.kind)
        }
        _ => "application/octet-stream".to_owned(),
    };
    Ok(TelegramMediaContent {
        kind: plan.kind,
        mime_type,
        file_name: plan.file_name.clone(),
        bytes,
    })
}

/// Downloads a chat's small profile photo. The bytes must be an image.
pub async fn download_chat_photo<T: TelegramTransport + ?Sized>(
    transport: &T,
    account_id: &AccountId,
    chat: &TelegramChat,
) -> Result<TelegramMediaContent, TelegramTransportError> {
    let photo = chat.photo.as_ref().ok_or(TelegramTransportError::MediaUnavailable)?;
    let bytes =
        transport.download_file(account_id, photo.small_file_id, MAX_CHAT_PHOTO_BYTES).await?;
    if bytes.len() as u64 > MAX_CHAT_PHOTO_BYTES {
        return Err(TelegramTransportError::MediaTooLarge);
    }
    let mime_type =
        sniff_image_mime(&bytes).ok_or(TelegramTransportError::MediaUnavailable)?.to_owned();
    Ok(TelegramMediaContent { kind: TelegramMessageKind::Photo, mime_type, file_name: None, bytes })
}

fn sniff_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else {
        None
    }
}

fn audio_mime(declared: Option<&str>, kind: TelegramMessageKind) -> String {
    let declared = declared.map(str::trim).map(str::to_ascii_lowercase).filter(|value| {
        value.len() <= 64
            && value.starts_with("audio/")
            && value.chars().all(|c| c.is_ascii_alphanumeric() || "/.+-".contains(c))
    });
    declared.unwrap_or_else(|| {
        if kind == TelegramMessageKind::Voice { "audio/ogg" } else { "audio/mpeg" }.to_owned()
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TelegramUpdatePage {
    pub messages: Vec<TelegramMessage>,
    pub cursor: Option<String>,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TelegramTransportError {
    #[error("Telegram authorization is required")]
    AuthRequired,
    #[error("Telegram authorization state is {0:?}")]
    AuthorizationState(TelegramAuthState),
    #[error("Telegram request was rate limited")]
    FloodWait { retry_after_seconds: u64 },
    #[error("Telegram permission was denied")]
    PermissionDenied,
    #[error("Telegram request timed out")]
    Timeout,
    #[error("Telegram network request failed")]
    Network,
    #[error("Telegram response was invalid")]
    InvalidResponse,
    #[error("TDLib returned invalid JSON")]
    InvalidJsonResponse,
    #[error("TDLib response is missing its type")]
    MissingResponseType,
    #[error("TDLib authorization response is missing a required field")]
    MissingAuthorizationField,
    #[error("TDLib returned an unknown authorization state")]
    UnknownAuthorizationState,
    #[error("TDLib returned an unknown connection state")]
    UnknownConnectionState,
    #[error("TDLib returned an error response")]
    TdlibErrorResponse,
    #[error("Telegram delivery outcome is unknown")]
    UnknownDelivery,
    #[error("Telegram operation was cancelled")]
    Cancelled,
    #[error("Telegram operation is unsupported by this transport")]
    Unsupported,
    #[error("native Telegram transport is unavailable")]
    NativeUnavailable,
    #[error("native Telegram transport returned an invalid protocol response")]
    NativeProtocol,
    #[error("native Telegram transport is closed")]
    NativeClosed,
    #[error("Telegram message has no downloadable media")]
    MediaUnavailable,
    #[error("Telegram media exceeds the allowed size")]
    MediaTooLarge,
}

/// Transport boundary for official TDLib or a deterministic synthetic test
/// implementation. Secret values are borrowed and never returned by the
/// contract.
#[async_trait]
pub trait TelegramTransport: Send + Sync {
    async fn initialize(
        &self,
        account_id: &AccountId,
        settings: TelegramAccountSettings,
        api_hash: &SecretValue,
        database_key: &SecretValue,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError>;

    async fn disconnect(&self, account_id: &AccountId) -> Result<(), TelegramTransportError>;

    async fn set_authentication_phone_number(
        &self,
        _account_id: &AccountId,
        _phone_number: &str,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    async fn check_authentication_code(
        &self,
        _account_id: &AccountId,
        _code: &str,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    async fn check_authentication_password(
        &self,
        _account_id: &AccountId,
        _password: &SecretValue,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    async fn request_qr_code_authentication(
        &self,
        _account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    async fn get_account_info(
        &self,
        _account_id: &AccountId,
    ) -> Result<TelegramAccountInfo, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    async fn cancel_authorization(
        &self,
        _account_id: &AccountId,
    ) -> Result<(), TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    async fn log_out(
        &self,
        _account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    async fn poll_updates(
        &self,
        account_id: &AccountId,
        cursor: Option<&Cursor>,
    ) -> Result<TelegramUpdatePage, TelegramTransportError>;

    async fn list_chats(
        &self,
        account_id: &AccountId,
    ) -> Result<Vec<TelegramChat>, TelegramTransportError>;

    async fn list_chat_history(
        &self,
        _account_id: &AccountId,
        _chat_id: &RemoteId,
        _from_message_id: Option<&RemoteId>,
        _limit: u32,
    ) -> Result<Vec<TelegramMessage>, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    async fn search_chats(
        &self,
        _account_id: &AccountId,
        _query: &str,
        _limit: u32,
    ) -> Result<Vec<TelegramChat>, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// Resolves a notify target to the ID of a one-to-one chat with it.
    async fn resolve_private_chat(
        &self,
        _account_id: &AccountId,
        _target: &TelegramNotifyTarget,
    ) -> Result<RemoteId, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// Loads one chat, including its profile photo metadata.
    async fn get_chat(
        &self,
        _account_id: &AccountId,
        _chat_id: &RemoteId,
    ) -> Result<TelegramChat, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// The signed-in account's own role in a chat. Transports that cannot
    /// tell fail closed.
    async fn get_own_chat_role(
        &self,
        _account_id: &AccountId,
        _chat_id: &RemoteId,
    ) -> Result<TelegramChatRole, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// Whether a chat is a one-to-one chat with a real person: not a bot, a
    /// channel, a group, Saved Messages, a secret chat or an official Telegram
    /// service account. Transports that cannot tell fail closed.
    async fn is_private_chat_with_person(
        &self,
        _account_id: &AccountId,
        _chat_id: &RemoteId,
    ) -> Result<bool, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// The ID of the newest incoming message the signed-in account has read
    /// in a chat, on any of its devices (0 when nothing was read). Transports
    /// that cannot tell fail closed.
    async fn get_last_read_inbox_message_id(
        &self,
        _account_id: &AccountId,
        _chat_id: &RemoteId,
    ) -> Result<i64, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// The ID of the newest outgoing message the other side has read in a
    /// one-to-one chat (0 when none). Transports that cannot tell fail closed.
    async fn get_last_read_outbox_message_id(
        &self,
        _account_id: &AccountId,
        _chat_id: &RemoteId,
    ) -> Result<i64, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// Members of a group, at most `limit`, without those who left or were
    /// banned (ADR-0037).
    async fn list_chat_members(
        &self,
        _account_id: &AccountId,
        _chat_id: &RemoteId,
        _limit: u32,
    ) -> Result<Vec<TelegramChatMember>, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// User IDs that viewed a message in a group. Telegram allows this only
    /// in small groups, for recent messages, and people may hide it; callers
    /// treat an error as "unknown".
    async fn get_message_viewers(
        &self,
        _account_id: &AccountId,
        _chat_id: &RemoteId,
        _message_id: &RemoteId,
    ) -> Result<Vec<i64>, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// The username and last message time of a chat, for choice cards
    /// (ADR-0038).
    async fn get_contact_card(
        &self,
        _account_id: &AccountId,
        _chat_id: &RemoteId,
    ) -> Result<TelegramContactCard, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// Sends a text with mentions of users by ID (ADR-0037).
    async fn send_text_with_mentions(
        &self,
        _account_id: &AccountId,
        _chat_id: &RemoteId,
        _text: &str,
        _mentions: &[TelegramMentionSpan],
        _reply_to_message_id: Option<&RemoteId>,
    ) -> Result<(), TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// Loads one message of a chat, including its media metadata.
    async fn get_message(
        &self,
        _account_id: &AccountId,
        _chat_id: &RemoteId,
        _message_id: &RemoteId,
    ) -> Result<TelegramMessage, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    /// Downloads a session-scoped file and returns its bytes. Implementations
    /// must refuse files larger than `max_bytes` and must not leave the file
    /// in an unencrypted cache after returning.
    async fn download_file(
        &self,
        _account_id: &AccountId,
        _file_id: i64,
        _max_bytes: u64,
    ) -> Result<Vec<u8>, TelegramTransportError> {
        Err(TelegramTransportError::Unsupported)
    }

    async fn send_text(
        &self,
        account_id: &AccountId,
        target: &RemoteTarget,
        text: &str,
    ) -> Result<(), TelegramTransportError>;

    async fn send_text_reply(
        &self,
        account_id: &AccountId,
        target: &RemoteTarget,
        text: &str,
        _reply_to_message_id: Option<&RemoteId>,
    ) -> Result<(), TelegramTransportError> {
        self.send_text(account_id, target, text).await
    }
}

/// Generic Telegram adapter. The adapter owns credential lookup and
/// normalization; transport implementations own protocol details.
pub struct TelegramAdapter<S, T> {
    credentials: Arc<S>,
    transport: Arc<T>,
    settings: TelegramAccountSettings,
}

impl<S, T> TelegramAdapter<S, T> {
    pub fn new(credentials: Arc<S>, transport: Arc<T>, settings: TelegramAccountSettings) -> Self {
        Self { credentials, transport, settings }
    }

    pub fn capabilities() -> AdapterCapabilities {
        AdapterCapabilities { receive_updates: true, send_text: true, list_chats: true }
    }
}

impl<S, T> TelegramAdapter<S, T>
where
    S: CredentialStore,
    T: TelegramTransport,
{
    fn credential_key(account_id: &AccountId, kind: &str) -> Result<CredentialKey, AdapterError> {
        CredentialKey::new(format!("telegram:account:{account_id}:{kind}"))
            .map_err(|_| AdapterError::AuthRequired)
    }

    fn credentials(
        &self,
        account_id: &AccountId,
    ) -> Result<(SecretValue, SecretValue), AdapterError> {
        let api_hash_key = Self::credential_key(account_id, "api_hash")?;
        let database_key = Self::credential_key(account_id, "tdlib_key")?;
        let api_hash = self.credentials.retrieve(&api_hash_key).map_err(map_credential_error)?;
        let database_key =
            self.credentials.retrieve(&database_key).map_err(map_credential_error)?;
        Ok((api_hash, database_key))
    }

    pub async fn list_chats(
        &self,
        account_id: &AccountId,
    ) -> Result<Vec<TelegramChat>, AdapterError> {
        self.credentials(account_id)?;
        self.transport.list_chats(account_id).await.map_err(map_transport_error)
    }

    pub async fn list_chat_history(
        &self,
        account_id: &AccountId,
        chat_id: &RemoteId,
        from_message_id: Option<&RemoteId>,
        limit: u32,
    ) -> Result<Vec<TelegramMessage>, AdapterError> {
        self.credentials(account_id)?;
        self.transport
            .list_chat_history(account_id, chat_id, from_message_id, limit)
            .await
            .map_err(map_transport_error)
    }

    pub async fn search_chats(
        &self,
        account_id: &AccountId,
        query: &str,
        limit: u32,
    ) -> Result<Vec<TelegramChat>, AdapterError> {
        self.credentials(account_id)?;
        self.transport.search_chats(account_id, query, limit).await.map_err(map_transport_error)
    }
}

#[async_trait]
impl<S, T> MessengerAdapter for TelegramAdapter<S, T>
where
    S: CredentialStore + 'static,
    T: TelegramTransport + 'static,
{
    fn platform(&self) -> Platform {
        Platform::Telegram
    }

    fn capabilities(&self) -> AdapterCapabilities {
        Self::capabilities()
    }

    async fn connect(&self, account_id: &AccountId) -> Result<ConnectionState, AdapterError> {
        let settings = self.settings.validate().map_err(map_transport_error)?;
        let (api_hash, database_key) = self.credentials(account_id)?;
        let snapshot = self
            .transport
            .initialize(account_id, settings, &api_hash, &database_key)
            .await
            .map_err(map_transport_error)?;
        match snapshot.state {
            TelegramAuthState::Ready => Ok(ConnectionState::Connected),
            TelegramAuthState::WaitTdlibParameters
            | TelegramAuthState::WaitEncryptionKey
            | TelegramAuthState::WaitPhoneNumber
            | TelegramAuthState::WaitCode
            | TelegramAuthState::WaitPassword
            | TelegramAuthState::WaitEmailAddress
            | TelegramAuthState::WaitEmailCode
            | TelegramAuthState::WaitOtherDeviceConfirmation
            | TelegramAuthState::WaitRegistration
            | TelegramAuthState::WaitPremiumPurchase => Ok(ConnectionState::AuthRequired),
            TelegramAuthState::LoggingOut
            | TelegramAuthState::Closing
            | TelegramAuthState::Closed
            | TelegramAuthState::Failed => Err(AdapterError::Failure),
        }
    }

    async fn disconnect(&self, account_id: &AccountId) -> Result<(), AdapterError> {
        self.transport.disconnect(account_id).await.map_err(map_transport_error)
    }

    async fn poll_updates(
        &self,
        account_id: &AccountId,
        cursor: Option<&Cursor>,
    ) -> Result<Vec<IncomingUpdate>, AdapterError> {
        self.credentials(account_id)?;
        let page =
            self.transport.poll_updates(account_id, cursor).await.map_err(map_transport_error)?;
        normalize_updates(account_id, page)
    }

    async fn send_text(&self, request: &AuthorizedSend) -> Result<SendReceipt, AdapterError> {
        let body = request.body.as_str();
        if body.chars().count() > MAX_TELEGRAM_TEXT_CHARS {
            return Err(AdapterError::InvalidResponse);
        }
        self.credentials(&request.account_id)?;
        self.transport
            .send_text(&request.account_id, &request.remote_target, body)
            .await
            .map_err(map_send_error)
            .map(|()| SendReceipt::Accepted)
    }
}

impl<S, T> TelegramAdapter<S, T>
where
    S: CredentialStore,
    T: TelegramTransport,
{
    pub async fn send_text_reply(
        &self,
        account_id: &AccountId,
        target: &RemoteTarget,
        text: &str,
        reply_to_message_id: Option<&RemoteId>,
    ) -> Result<(), AdapterError> {
        if text.chars().count() > MAX_TELEGRAM_TEXT_CHARS {
            return Err(AdapterError::InvalidResponse);
        }
        self.credentials(account_id)?;
        self.transport
            .send_text_reply(account_id, target, text, reply_to_message_id)
            .await
            .map_err(map_transport_error)
    }

    pub async fn get_account_info(
        &self,
        account_id: &AccountId,
    ) -> Result<TelegramAccountInfo, AdapterError> {
        self.credentials(account_id)?;
        self.transport.get_account_info(account_id).await.map_err(map_transport_error)
    }
}

fn normalize_updates(
    account_id: &AccountId,
    page: TelegramUpdatePage,
) -> Result<Vec<IncomingUpdate>, AdapterError> {
    let received_at = UtcTimestamp::parse(
        &OffsetDateTime::now_utc().format(&Rfc3339).map_err(|_| AdapterError::InvalidResponse)?,
    )
    .map_err(|_| AdapterError::InvalidResponse)?;
    let next_cursor = page
        .cursor
        .map(|value| {
            Ok(SyncCursor {
                account_id: account_id.clone(),
                stream: StreamId::new(TELEGRAM_UPDATE_STREAM)
                    .map_err(|_| AdapterError::InvalidResponse)?,
                cursor: Cursor::new(value).map_err(|_| AdapterError::InvalidResponse)?,
                updated_at: received_at.clone(),
            })
        })
        .transpose()?;

    page.messages
        .into_iter()
        .map(|message| {
            if message.timestamp_ms < 0 {
                return Err(AdapterError::InvalidResponse);
            }
            let remote_event_id = RemoteId::new(format!(
                "telegram:message:{}:{}",
                message.chat_id, message.message_id
            ))
            .map_err(|_| AdapterError::InvalidResponse)?;
            let normalized_payload = json!({
                "kind": "message",
                "message_id": message.message_id.as_str(),
                "chat_id": message.chat_id.as_str(),
                "sender_id": message.sender_id.as_str(),
                "text": message.text.as_str(),
                "timestamp_ms": message.timestamp_ms,
            });
            Ok(IncomingUpdate {
                event: InboundEvent {
                    account_id: account_id.clone(),
                    remote_event_id,
                    normalized_payload,
                    received_at: received_at.clone(),
                },
                message: None,
                cursor: next_cursor.clone(),
            })
        })
        .collect()
}

fn map_credential_error(error: wall_e_core::CredentialError) -> AdapterError {
    match error {
        wall_e_core::CredentialError::NotFound => AdapterError::AuthRequired,
        wall_e_core::CredentialError::Unavailable => AdapterError::Failure,
        _ => AdapterError::AuthRequired,
    }
}

fn map_transport_error(error: TelegramTransportError) -> AdapterError {
    match error {
        TelegramTransportError::AuthRequired
        | TelegramTransportError::AuthorizationState(
            TelegramAuthState::WaitTdlibParameters
            | TelegramAuthState::WaitEncryptionKey
            | TelegramAuthState::WaitPhoneNumber
            | TelegramAuthState::WaitCode
            | TelegramAuthState::WaitPassword
            | TelegramAuthState::WaitEmailAddress
            | TelegramAuthState::WaitEmailCode
            | TelegramAuthState::WaitOtherDeviceConfirmation
            | TelegramAuthState::WaitRegistration
            | TelegramAuthState::WaitPremiumPurchase,
        ) => AdapterError::AuthRequired,
        TelegramTransportError::FloodWait { retry_after_seconds } => {
            AdapterError::RateLimited { retry_after_seconds: Some(retry_after_seconds) }
        }
        TelegramTransportError::PermissionDenied => AdapterError::PermissionDenied,
        TelegramTransportError::Timeout | TelegramTransportError::Network => AdapterError::Network,
        TelegramTransportError::InvalidResponse
        | TelegramTransportError::InvalidJsonResponse
        | TelegramTransportError::MissingResponseType
        | TelegramTransportError::MissingAuthorizationField
        | TelegramTransportError::UnknownAuthorizationState
        | TelegramTransportError::UnknownConnectionState
        | TelegramTransportError::TdlibErrorResponse => AdapterError::InvalidResponse,
        TelegramTransportError::UnknownDelivery => AdapterError::UnknownDelivery,
        TelegramTransportError::Cancelled => AdapterError::Cancelled,
        TelegramTransportError::AuthorizationState(_)
        | TelegramTransportError::Unsupported
        | TelegramTransportError::NativeUnavailable
        | TelegramTransportError::NativeClosed
        | TelegramTransportError::MediaUnavailable
        | TelegramTransportError::MediaTooLarge => AdapterError::Failure,
        TelegramTransportError::NativeProtocol => AdapterError::InvalidResponse,
    }
}

fn map_send_error(error: TelegramTransportError) -> AdapterError {
    match error {
        TelegramTransportError::Timeout
        | TelegramTransportError::Network
        | TelegramTransportError::UnknownDelivery => AdapterError::UnknownDelivery,
        other => map_transport_error(other),
    }
}

/// A deterministic transport for contract tests and local development. It
/// never opens a network connection and ignores secret contents.
pub struct MockTelegramTransport {
    auth_state: Mutex<TelegramAuthState>,
    qr_link: Mutex<Option<String>>,
    update_page: Mutex<TelegramUpdatePage>,
    chats: Mutex<Vec<TelegramChat>>,
    send_error: Mutex<Option<TelegramTransportError>>,
    sent: Mutex<Vec<(AccountId, RemoteTarget, String)>>,
    sent_replies: Mutex<Vec<Option<RemoteId>>>,
    expected_code: Mutex<Option<String>>,
    two_step: Mutex<MockTwoStep>,
    registration_required: Mutex<bool>,
    media_files: Mutex<std::collections::BTreeMap<i64, Vec<u8>>>,
    downloaded_files: Mutex<Vec<i64>>,
}

/// Synthetic two-step verification behaviour. The default accepts any
/// password so existing fixtures keep their meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MockTwoStep {
    AnyPassword,
    Disabled,
    Password(String),
}

impl Default for MockTelegramTransport {
    fn default() -> Self {
        Self {
            auth_state: Mutex::new(TelegramAuthState::WaitPhoneNumber),
            qr_link: Mutex::new(None),
            update_page: Mutex::new(TelegramUpdatePage::default()),
            chats: Mutex::new(Vec::new()),
            send_error: Mutex::new(None),
            sent: Mutex::new(Vec::new()),
            sent_replies: Mutex::new(Vec::new()),
            expected_code: Mutex::new(None),
            two_step: Mutex::new(MockTwoStep::AnyPassword),
            registration_required: Mutex::new(false),
            media_files: Mutex::new(std::collections::BTreeMap::new()),
            downloaded_files: Mutex::new(Vec::new()),
        }
    }
}

impl MockTelegramTransport {
    pub fn new(auth_state: TelegramAuthState) -> Self {
        Self { auth_state: Mutex::new(auth_state), ..Self::default() }
    }

    pub fn set_auth_state(&self, state: TelegramAuthState) {
        *self.auth_state.lock().expect("mock Telegram auth lock is not poisoned") = state;
        if state != TelegramAuthState::WaitOtherDeviceConfirmation {
            *self.qr_link.lock().expect("mock Telegram QR lock is not poisoned") = None;
        }
    }

    /// Only this code is accepted; any other code is rejected the way TDLib
    /// rejects `PHONE_CODE_INVALID`, leaving the state at code entry.
    pub fn set_expected_code(&self, code: &str) {
        *self.expected_code.lock().expect("mock Telegram code lock is not poisoned") =
            Some(code.to_owned());
    }

    /// The account has no two-step verification: a valid code signs in.
    pub fn disable_two_step(&self) {
        *self.two_step.lock().expect("mock Telegram 2FA lock is not poisoned") =
            MockTwoStep::Disabled;
    }

    /// Only this two-step password is accepted; others are rejected the way
    /// TDLib rejects `PASSWORD_HASH_INVALID`, leaving the state unchanged.
    pub fn set_two_step_password(&self, password: &str) {
        *self.two_step.lock().expect("mock Telegram 2FA lock is not poisoned") =
            MockTwoStep::Password(password.to_owned());
    }

    /// The phone number has no Telegram account: a valid code moves TDLib to
    /// `authorizationStateWaitRegistration`, which WALL-E never completes.
    pub fn set_registration_required(&self, required: bool) {
        *self
            .registration_required
            .lock()
            .expect("mock Telegram registration lock is not poisoned") = required;
    }

    /// Simulates the other device confirming a QR login, which TDLib reports
    /// as an `updateAuthorizationState` to Ready.
    pub fn confirm_qr_login(&self) -> Result<(), TelegramTransportError> {
        let mut state = self.auth_state.lock().expect("mock Telegram auth lock is not poisoned");
        if *state != TelegramAuthState::WaitOtherDeviceConfirmation {
            return Err(TelegramTransportError::AuthorizationState(*state));
        }
        *state = TelegramAuthState::Ready;
        drop(state);
        *self.qr_link.lock().expect("mock Telegram QR lock is not poisoned") = None;
        Ok(())
    }

    pub fn set_qr_link(&self, link: Option<String>) {
        *self.qr_link.lock().expect("mock Telegram QR lock is not poisoned") = link;
    }

    fn authorization_snapshot(&self) -> TelegramAuthorizationSnapshot {
        let state = *self.auth_state.lock().expect("mock Telegram auth lock is not poisoned");
        let qr_link = if state == TelegramAuthState::WaitOtherDeviceConfirmation {
            self.qr_link.lock().expect("mock Telegram QR lock is not poisoned").clone()
        } else {
            None
        };
        TelegramAuthorizationSnapshot {
            state,
            qr_link,
            connection_state: TelegramConnectionState::Disconnected,
        }
    }

    pub fn set_chats(&self, chats: Vec<TelegramChat>) {
        *self.chats.lock().expect("mock Telegram chat lock is not poisoned") = chats;
    }

    pub fn set_update_page(&self, page: TelegramUpdatePage) {
        *self.update_page.lock().expect("mock Telegram update lock is not poisoned") = page;
    }

    /// Registers synthetic bytes for a file ID.
    pub fn set_media_file(&self, file_id: i64, bytes: Vec<u8>) {
        self.media_files
            .lock()
            .expect("mock Telegram media lock is not poisoned")
            .insert(file_id, bytes);
    }

    /// File IDs requested through `download_file`, in order.
    pub fn downloaded_files(&self) -> Vec<i64> {
        self.downloaded_files.lock().expect("mock Telegram download lock is not poisoned").clone()
    }

    pub fn set_send_error(&self, error: Option<TelegramTransportError>) {
        *self.send_error.lock().expect("mock Telegram send lock is not poisoned") = error;
    }

    pub fn sent(&self) -> Vec<(AccountId, RemoteTarget, String)> {
        self.sent.lock().expect("mock Telegram sent lock is not poisoned").clone()
    }

    pub fn sent_replies(&self) -> Vec<Option<RemoteId>> {
        self.sent_replies.lock().expect("mock Telegram reply lock is not poisoned").clone()
    }
}

#[async_trait]
impl TelegramTransport for MockTelegramTransport {
    async fn initialize(
        &self,
        _account_id: &AccountId,
        _settings: TelegramAccountSettings,
        _api_hash: &SecretValue,
        _database_key: &SecretValue,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        Ok(self.authorization_snapshot())
    }

    async fn disconnect(&self, _account_id: &AccountId) -> Result<(), TelegramTransportError> {
        Ok(())
    }

    async fn set_authentication_phone_number(
        &self,
        _account_id: &AccountId,
        _phone_number: &str,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let mut state = self.auth_state.lock().expect("mock Telegram auth lock is not poisoned");
        if *state != TelegramAuthState::WaitPhoneNumber {
            return Err(TelegramTransportError::AuthorizationState(*state));
        }
        *state = TelegramAuthState::WaitCode;
        Ok(TelegramAuthorizationSnapshot::new(*state))
    }

    async fn check_authentication_code(
        &self,
        _account_id: &AccountId,
        code: &str,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let mut state = self.auth_state.lock().expect("mock Telegram auth lock is not poisoned");
        if *state != TelegramAuthState::WaitCode {
            return Err(TelegramTransportError::AuthorizationState(*state));
        }
        let expected =
            self.expected_code.lock().expect("mock Telegram code lock is not poisoned").clone();
        if expected.is_some_and(|expected| expected != code) {
            return Err(TelegramTransportError::TdlibErrorResponse);
        }
        let registration_required = *self
            .registration_required
            .lock()
            .expect("mock Telegram registration lock is not poisoned");
        let two_step =
            self.two_step.lock().expect("mock Telegram 2FA lock is not poisoned").clone();
        *state = if registration_required {
            TelegramAuthState::WaitRegistration
        } else if two_step == MockTwoStep::Disabled {
            TelegramAuthState::Ready
        } else {
            TelegramAuthState::WaitPassword
        };
        Ok(TelegramAuthorizationSnapshot::new(*state))
    }

    async fn check_authentication_password(
        &self,
        _account_id: &AccountId,
        password: &SecretValue,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let mut state = self.auth_state.lock().expect("mock Telegram auth lock is not poisoned");
        if *state != TelegramAuthState::WaitPassword {
            return Err(TelegramTransportError::AuthorizationState(*state));
        }
        if let MockTwoStep::Password(expected) =
            &*self.two_step.lock().expect("mock Telegram 2FA lock is not poisoned")
            && password.expose() != expected
        {
            return Err(TelegramTransportError::TdlibErrorResponse);
        }
        *state = TelegramAuthState::Ready;
        Ok(TelegramAuthorizationSnapshot::new(*state))
    }

    async fn get_account_info(
        &self,
        _account_id: &AccountId,
    ) -> Result<TelegramAccountInfo, TelegramTransportError> {
        let state = *self.auth_state.lock().expect("mock Telegram auth lock is not poisoned");
        if state != TelegramAuthState::Ready {
            return Err(TelegramTransportError::AuthorizationState(state));
        }
        Ok(TelegramAccountInfo {
            user_id: RemoteId::new("1001").expect("synthetic user ID is valid"),
            first_name: "Synthetic".to_owned(),
            last_name: Some("Telegram User".to_owned()),
            username: Some("synthetic_user".to_owned()),
            phone_number: None,
            is_premium: false,
        })
    }

    async fn cancel_authorization(
        &self,
        _account_id: &AccountId,
    ) -> Result<(), TelegramTransportError> {
        *self.auth_state.lock().expect("mock Telegram auth lock is not poisoned") =
            TelegramAuthState::Closed;
        Ok(())
    }

    async fn request_qr_code_authentication(
        &self,
        _account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        let mut state = self.auth_state.lock().expect("mock Telegram auth lock is not poisoned");
        if *state != TelegramAuthState::WaitPhoneNumber {
            return Err(TelegramTransportError::AuthorizationState(*state));
        }
        *state = TelegramAuthState::WaitOtherDeviceConfirmation;
        drop(state);
        Ok(self.authorization_snapshot())
    }

    async fn log_out(
        &self,
        _account_id: &AccountId,
    ) -> Result<TelegramAuthorizationSnapshot, TelegramTransportError> {
        *self.auth_state.lock().expect("mock Telegram auth lock is not poisoned") =
            TelegramAuthState::Closed;
        Ok(TelegramAuthorizationSnapshot::new(TelegramAuthState::Closed))
    }

    async fn poll_updates(
        &self,
        _account_id: &AccountId,
        _cursor: Option<&Cursor>,
    ) -> Result<TelegramUpdatePage, TelegramTransportError> {
        Ok(self.update_page.lock().expect("mock Telegram update lock is not poisoned").clone())
    }

    async fn list_chats(
        &self,
        _account_id: &AccountId,
    ) -> Result<Vec<TelegramChat>, TelegramTransportError> {
        // TDLib answers chat requests before authorization with error 401,
        // which the native transport maps to `AuthRequired`.
        if *self.auth_state.lock().expect("mock Telegram auth lock is not poisoned")
            != TelegramAuthState::Ready
        {
            return Err(TelegramTransportError::AuthRequired);
        }
        Ok(self.chats.lock().expect("mock Telegram chat lock is not poisoned").clone())
    }

    async fn list_chat_history(
        &self,
        _account_id: &AccountId,
        chat_id: &RemoteId,
        _from_message_id: Option<&RemoteId>,
        limit: u32,
    ) -> Result<Vec<TelegramMessage>, TelegramTransportError> {
        Ok(self
            .update_page
            .lock()
            .expect("mock Telegram update lock is not poisoned")
            .messages
            .iter()
            .filter(|message| message.chat_id == *chat_id)
            .take(limit as usize)
            .cloned()
            .collect())
    }

    async fn search_chats(
        &self,
        _account_id: &AccountId,
        query: &str,
        limit: u32,
    ) -> Result<Vec<TelegramChat>, TelegramTransportError> {
        let query = query.trim().to_ascii_lowercase();
        Ok(self
            .chats
            .lock()
            .expect("mock Telegram chat lock is not poisoned")
            .iter()
            .filter(|chat| chat.title.as_str().to_ascii_lowercase().contains(&query))
            .take(limit as usize)
            .cloned()
            .collect())
    }

    async fn resolve_private_chat(
        &self,
        _account_id: &AccountId,
        target: &TelegramNotifyTarget,
    ) -> Result<RemoteId, TelegramTransportError> {
        let id = match target {
            TelegramNotifyTarget::SavedMessages => "1000".to_owned(),
            TelegramNotifyTarget::Username(name) => format!("{}", 2000 + name.len()),
            TelegramNotifyTarget::UserId(id) => id.to_string(),
        };
        RemoteId::new(id).map_err(|_| TelegramTransportError::InvalidResponse)
    }

    async fn get_chat(
        &self,
        _account_id: &AccountId,
        chat_id: &RemoteId,
    ) -> Result<TelegramChat, TelegramTransportError> {
        self.chats
            .lock()
            .expect("mock Telegram chat lock is not poisoned")
            .iter()
            .find(|chat| chat.remote_chat_id == *chat_id)
            .cloned()
            .ok_or(TelegramTransportError::InvalidResponse)
    }

    async fn get_message(
        &self,
        _account_id: &AccountId,
        chat_id: &RemoteId,
        message_id: &RemoteId,
    ) -> Result<TelegramMessage, TelegramTransportError> {
        self.update_page
            .lock()
            .expect("mock Telegram update lock is not poisoned")
            .messages
            .iter()
            .find(|message| message.chat_id == *chat_id && message.message_id == *message_id)
            .cloned()
            .ok_or(TelegramTransportError::InvalidResponse)
    }

    async fn download_file(
        &self,
        _account_id: &AccountId,
        file_id: i64,
        max_bytes: u64,
    ) -> Result<Vec<u8>, TelegramTransportError> {
        self.downloaded_files
            .lock()
            .expect("mock Telegram download lock is not poisoned")
            .push(file_id);
        let bytes = self
            .media_files
            .lock()
            .expect("mock Telegram media lock is not poisoned")
            .get(&file_id)
            .cloned()
            .ok_or(TelegramTransportError::MediaUnavailable)?;
        if bytes.len() as u64 > max_bytes {
            return Err(TelegramTransportError::MediaTooLarge);
        }
        Ok(bytes)
    }

    async fn send_text(
        &self,
        account_id: &AccountId,
        target: &RemoteTarget,
        text: &str,
    ) -> Result<(), TelegramTransportError> {
        if let Some(error) =
            self.send_error.lock().expect("mock Telegram send lock is not poisoned").clone()
        {
            return Err(error);
        }
        self.sent.lock().expect("mock Telegram sent lock is not poisoned").push((
            account_id.clone(),
            target.clone(),
            text.to_owned(),
        ));
        self.sent_replies.lock().expect("mock Telegram reply lock is not poisoned").push(None);
        Ok(())
    }

    async fn send_text_reply(
        &self,
        account_id: &AccountId,
        target: &RemoteTarget,
        text: &str,
        _reply_to_message_id: Option<&RemoteId>,
    ) -> Result<(), TelegramTransportError> {
        if let Some(error) =
            self.send_error.lock().expect("mock Telegram send lock is not poisoned").clone()
        {
            return Err(error);
        }
        self.sent.lock().expect("mock Telegram sent lock is not poisoned").push((
            account_id.clone(),
            target.clone(),
            text.to_owned(),
        ));
        self.sent_replies
            .lock()
            .expect("mock Telegram reply lock is not poisoned")
            .push(_reply_to_message_id.cloned());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wall_e_core::ids::{ChatId, IdentityId, OutboxId};
    use wall_e_core::models::OutboxItem;
    use wall_e_core::policy::{AutomationOperation, PermissionRequest, TargetScope};
    use wall_e_core::value_objects::UtcTimestamp;
    use wall_e_platform::MockCredentialStore;
    use wall_e_runtime::{AdapterRegistry, ConnectionManager};

    fn account(value: &str) -> AccountId {
        AccountId::new(value).unwrap()
    }

    fn adapter(
        store: Arc<MockCredentialStore>,
        transport: Arc<MockTelegramTransport>,
    ) -> TelegramAdapter<MockCredentialStore, MockTelegramTransport> {
        TelegramAdapter::new(store, transport, TelegramAccountSettings { api_id: 12345 })
    }

    fn store_credentials(store: &MockCredentialStore, account_id: &AccountId) {
        for (kind, value) in [("api_hash", "synthetic-api-hash"), ("tdlib_key", "synthetic-db-key")]
        {
            let key = CredentialKey::new(format!("telegram:account:{account_id}:{kind}")).unwrap();
            store.create(&key, &SecretValue::new(value).unwrap()).unwrap();
        }
    }

    fn send_request(account_id: AccountId) -> AuthorizedSend {
        AuthorizedSend {
            account_id: account_id.clone(),
            chat_id: ChatId::new("chat-1").unwrap(),
            recipient_id: IdentityId::new("identity-1").unwrap(),
            remote_target: RemoteTarget::Chat(RemoteId::new("telegram-chat-42").unwrap()),
            body: MessageBody::new("synthetic message").unwrap(),
            outbox: OutboxItem {
                id: OutboxId::new("outbox-1").unwrap(),
                account_id: account_id.clone(),
                chat_id: ChatId::new("chat-1").unwrap(),
                idempotency_key: "synthetic-key".to_owned(),
                payload: json!({}),
                state: "pending".to_owned(),
                attempts: 0,
                available_at: UtcTimestamp::parse("2026-12-06T00:00:00Z").unwrap(),
                created_at: UtcTimestamp::parse("2026-12-06T00:00:00Z").unwrap(),
            },
            permission: PermissionRequest {
                target: TargetScope {
                    account_id,
                    chat_id: ChatId::new("chat-1").unwrap(),
                    recipient_id: IdentityId::new("identity-1").unwrap(),
                },
                operation: AutomationOperation::AutomatedSend,
                expected_generation: 0,
                platform_capability: true,
            },
        }
    }

    #[tokio::test]
    async fn missing_or_partial_credentials_fail_closed() {
        let store = Arc::new(MockCredentialStore::new());
        let transport = Arc::new(MockTelegramTransport::new(TelegramAuthState::Ready));
        let adapter = adapter(store.clone(), transport);
        assert_eq!(adapter.connect(&account("telegram-a")).await, Err(AdapterError::AuthRequired));

        let key = CredentialKey::new("telegram:account:telegram-a:api_hash").unwrap();
        store.create(&key, &SecretValue::new("synthetic-api-hash").unwrap()).unwrap();
        assert_eq!(adapter.connect(&account("telegram-a")).await, Err(AdapterError::AuthRequired));
    }

    #[tokio::test]
    async fn authorization_is_not_connected_until_ready() {
        let store = Arc::new(MockCredentialStore::new());
        let account_id = account("telegram-a");
        store_credentials(&store, &account_id);
        let transport = Arc::new(MockTelegramTransport::new(TelegramAuthState::WaitCode));
        let adapter = adapter(store, transport.clone());
        assert_eq!(adapter.connect(&account_id).await, Ok(ConnectionState::AuthRequired));
        transport.set_auth_state(TelegramAuthState::Ready);
        assert_eq!(adapter.connect(&account_id).await, Ok(ConnectionState::Connected));
    }

    #[tokio::test]
    async fn registry_and_connection_manager_preserve_telegram_auth_state() {
        let store = Arc::new(MockCredentialStore::new());
        let account_id = account("telegram-a");
        store_credentials(&store, &account_id);
        let transport = Arc::new(MockTelegramTransport::new(TelegramAuthState::WaitPassword));
        let adapter = Arc::new(adapter(store, transport));
        let registry = AdapterRegistry::default();
        registry.register(adapter).unwrap();
        let manager = ConnectionManager::new(registry);

        assert_eq!(
            manager.connect(&account_id, Platform::Telegram).await,
            Ok(ConnectionState::AuthRequired)
        );
        assert_eq!(manager.state(&account_id), ConnectionState::AuthRequired);
    }

    #[tokio::test]
    async fn disconnect_does_not_depend_on_credentials_still_existing() {
        let store = Arc::new(MockCredentialStore::new());
        let transport = Arc::new(MockTelegramTransport::new(TelegramAuthState::Ready));
        let adapter = adapter(store, transport);
        assert_eq!(adapter.disconnect(&account("telegram-a")).await, Ok(()));
    }

    #[tokio::test]
    async fn incoming_messages_are_normalized_with_account_bound_ids_and_cursor() {
        let store = Arc::new(MockCredentialStore::new());
        let account_id = account("telegram-a");
        store_credentials(&store, &account_id);
        let transport = Arc::new(MockTelegramTransport::new(TelegramAuthState::Ready));
        transport.set_update_page(TelegramUpdatePage {
            messages: vec![TelegramMessage {
                message_id: RemoteId::new("message-7").unwrap(),
                chat_id: RemoteId::new("chat-42").unwrap(),
                sender_id: RemoteId::new("user-9").unwrap(),
                text: MessageBody::new("synthetic hello").unwrap(),
                timestamp_ms: 1_700_000_000_000,
                outgoing: false,
                kind: TelegramMessageKind::Text,
                media_name: None,
                media: None,
                reply_to_message_id: None,
                mentions: TelegramMentions::default(),
            }],
            cursor: Some("cursor-7".to_owned()),
        });
        let updates = adapter(store, transport).poll_updates(&account_id, None).await.unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].event.account_id, account_id);
        assert_eq!(updates[0].event.remote_event_id.as_str(), "telegram:message:chat-42:message-7");
        assert_eq!(updates[0].event.normalized_payload["text"], "synthetic hello");
        assert_eq!(updates[0].cursor.as_ref().unwrap().cursor.as_str(), "cursor-7");
    }

    #[tokio::test]
    async fn client_operations_support_search_history_unread_and_replies() {
        let store = Arc::new(MockCredentialStore::new());
        let account_id = account("telegram-a");
        store_credentials(&store, &account_id);
        let transport = Arc::new(MockTelegramTransport::new(TelegramAuthState::Ready));
        let chat_id = RemoteId::new("chat-42").unwrap();
        transport.set_chats(vec![TelegramChat {
            remote_chat_id: chat_id.clone(),
            title: DisplayName::new("Synthetic group").unwrap(),
            kind: ChatKind::Group,
            unread_count: 3,
            photo: None,
        }]);
        transport.set_update_page(TelegramUpdatePage {
            messages: vec![TelegramMessage {
                message_id: RemoteId::new("message-7").unwrap(),
                chat_id: chat_id.clone(),
                sender_id: RemoteId::new("user-9").unwrap(),
                text: MessageBody::new("synthetic reply target").unwrap(),
                timestamp_ms: 1_700_000_000_000,
                outgoing: false,
                kind: TelegramMessageKind::Text,
                media_name: None,
                media: None,
                reply_to_message_id: None,
                mentions: TelegramMentions::default(),
            }],
            cursor: None,
        });
        let adapter = adapter(store, transport.clone());

        assert_eq!(adapter.list_chats(&account_id).await.unwrap()[0].unread_count, 3);
        assert_eq!(adapter.search_chats(&account_id, "group", 10).await.unwrap().len(), 1);
        assert_eq!(
            adapter.list_chat_history(&account_id, &chat_id, None, 10).await.unwrap().len(),
            1
        );
        adapter
            .send_text_reply(
                &account_id,
                &RemoteTarget::Chat(chat_id),
                "synthetic response",
                Some(&RemoteId::new("message-7").unwrap()),
            )
            .await
            .unwrap();
        assert_eq!(transport.sent_replies().len(), 1);
        assert_eq!(transport.sent_replies()[0].as_ref().map(RemoteId::as_str), Some("message-7"));
    }

    #[tokio::test]
    async fn outgoing_send_preserves_explicit_target_and_account_isolation() {
        let store = Arc::new(MockCredentialStore::new());
        let account_id = account("telegram-a");
        store_credentials(&store, &account_id);
        let transport = Arc::new(MockTelegramTransport::new(TelegramAuthState::Ready));
        let adapter = adapter(store, transport.clone());
        assert_eq!(
            adapter.send_text(&send_request(account_id.clone())).await,
            Ok(SendReceipt::Accepted)
        );
        assert_eq!(transport.sent()[0].0, account_id);
        assert_eq!(
            transport.sent()[0].1,
            RemoteTarget::Chat(RemoteId::new("telegram-chat-42").unwrap())
        );
        assert_eq!(
            adapter.send_text(&send_request(account("telegram-b"))).await,
            Err(AdapterError::AuthRequired)
        );
    }

    #[tokio::test]
    async fn flood_wait_and_ambiguous_delivery_are_mapped_conservatively() {
        let store = Arc::new(MockCredentialStore::new());
        let account_id = account("telegram-a");
        store_credentials(&store, &account_id);
        let transport = Arc::new(MockTelegramTransport::new(TelegramAuthState::Ready));
        let adapter = adapter(store, transport.clone());
        transport
            .set_send_error(Some(TelegramTransportError::FloodWait { retry_after_seconds: 12 }));
        assert_eq!(
            adapter.send_text(&send_request(account_id.clone())).await,
            Err(AdapterError::RateLimited { retry_after_seconds: Some(12) })
        );
        transport.set_send_error(Some(TelegramTransportError::Timeout));
        assert_eq!(
            adapter.send_text(&send_request(account_id)).await,
            Err(AdapterError::UnknownDelivery)
        );
    }

    #[tokio::test]
    async fn synthetic_authorization_transitions_require_the_expected_state() {
        let transport = MockTelegramTransport::default();
        let account_id = account("telegram-a");
        let api_hash = SecretValue::new("synthetic-api-hash").unwrap();
        let database_key = SecretValue::new("synthetic-db-key").unwrap();

        assert_eq!(
            transport
                .initialize(
                    &account_id,
                    TelegramAccountSettings { api_id: 12345 },
                    &api_hash,
                    &database_key
                )
                .await,
            Ok(TelegramAuthorizationSnapshot::new(TelegramAuthState::WaitPhoneNumber))
        );
        assert_eq!(
            transport.set_authentication_phone_number(&account_id, "+15550001111").await,
            Ok(TelegramAuthorizationSnapshot::new(TelegramAuthState::WaitCode))
        );
        assert_eq!(
            transport.check_authentication_code(&account_id, "12345").await,
            Ok(TelegramAuthorizationSnapshot::new(TelegramAuthState::WaitPassword))
        );
        assert_eq!(
            transport
                .check_authentication_password(
                    &account_id,
                    &SecretValue::new("synthetic-password").unwrap()
                )
                .await,
            Ok(TelegramAuthorizationSnapshot::new(TelegramAuthState::Ready))
        );
        assert_eq!(transport.get_account_info(&account_id).await.unwrap().first_name, "Synthetic");
        assert_eq!(
            transport.log_out(&account_id).await,
            Ok(TelegramAuthorizationSnapshot::new(TelegramAuthState::Closed))
        );
    }

    #[tokio::test]
    async fn account_info_requires_ready_authorization() {
        let transport = MockTelegramTransport::default();
        let account_id = account("telegram-a");
        assert!(matches!(
            transport.get_account_info(&account_id).await,
            Err(TelegramTransportError::AuthorizationState(TelegramAuthState::WaitPhoneNumber))
        ));
    }

    #[tokio::test]
    async fn synthetic_qr_flow_refreshes_and_cancels_without_a_scannable_fixture() {
        let transport = MockTelegramTransport::default();
        let account_id = account("telegram-a");
        transport.set_qr_link(Some("tg://login?token=synthetic-one".to_owned()));

        let first = transport.request_qr_code_authentication(&account_id).await.unwrap();
        assert_eq!(first.state, TelegramAuthState::WaitOtherDeviceConfirmation);
        assert_eq!(first.qr_link.as_deref(), Some("tg://login?token=synthetic-one"));

        transport.set_auth_state(TelegramAuthState::WaitPhoneNumber);
        transport.set_qr_link(Some("tg://login?token=synthetic-two".to_owned()));
        let refreshed = transport.request_qr_code_authentication(&account_id).await.unwrap();
        assert_ne!(first.qr_link, refreshed.qr_link);

        transport.cancel_authorization(&account_id).await.unwrap();
        assert_eq!(
            transport
                .initialize(
                    &account_id,
                    TelegramAccountSettings { api_id: 12345 },
                    &SecretValue::new("synthetic-api-hash").unwrap(),
                    &SecretValue::new("synthetic-db-key").unwrap(),
                )
                .await
                .unwrap()
                .qr_link,
            None
        );
    }

    fn synthetic_chats() -> Vec<TelegramChat> {
        vec![
            TelegramChat {
                remote_chat_id: RemoteId::new("1001").unwrap(),
                title: DisplayName::new("Synthetic contact").unwrap(),
                kind: ChatKind::Direct,
                unread_count: 2,
                photo: None,
            },
            TelegramChat {
                remote_chat_id: RemoteId::new("-100200").unwrap(),
                title: DisplayName::new("Synthetic group").unwrap(),
                kind: ChatKind::Group,
                unread_count: 0,
                photo: None,
            },
            TelegramChat {
                remote_chat_id: RemoteId::new("-100300").unwrap(),
                title: DisplayName::new("Synthetic channel").unwrap(),
                kind: ChatKind::Channel,
                unread_count: 7,
                photo: None,
            },
        ]
    }

    /// Adapter wired to a mock transport with stored credentials and chats.
    fn signed_out_adapter(
        account_id: &AccountId,
    ) -> (Arc<MockTelegramTransport>, TelegramAdapter<MockCredentialStore, MockTelegramTransport>)
    {
        let store = Arc::new(MockCredentialStore::new());
        store_credentials(&store, account_id);
        let transport = Arc::new(MockTelegramTransport::default());
        transport.set_chats(synthetic_chats());
        let adapter = adapter(store, Arc::clone(&transport));
        (transport, adapter)
    }

    #[tokio::test]
    async fn phone_code_and_two_step_password_sign_in_then_lists_chats() {
        let account_id = account("telegram-a");
        let (transport, adapter) = signed_out_adapter(&account_id);
        transport.set_expected_code("24680");
        transport.set_two_step_password("synthetic-2fa");

        assert_eq!(adapter.connect(&account_id).await, Ok(ConnectionState::AuthRequired));
        assert_eq!(adapter.list_chats(&account_id).await, Err(AdapterError::AuthRequired));

        let phone = transport.set_authentication_phone_number(&account_id, "+15550001111").await;
        assert_eq!(phone.unwrap().state, TelegramAuthState::WaitCode);
        let code = transport.check_authentication_code(&account_id, "24680").await;
        assert_eq!(code.unwrap().state, TelegramAuthState::WaitPassword);
        assert_eq!(adapter.list_chats(&account_id).await, Err(AdapterError::AuthRequired));
        let password = transport
            .check_authentication_password(&account_id, &SecretValue::new("synthetic-2fa").unwrap())
            .await;
        assert_eq!(password.unwrap().state, TelegramAuthState::Ready);

        assert_eq!(adapter.connect(&account_id).await, Ok(ConnectionState::Connected));
        assert_eq!(adapter.list_chats(&account_id).await, Ok(synthetic_chats()));
        assert_eq!(adapter.get_account_info(&account_id).await.unwrap().first_name, "Synthetic");
    }

    #[tokio::test]
    async fn phone_code_without_two_step_signs_in_directly() {
        let account_id = account("telegram-a");
        let (transport, adapter) = signed_out_adapter(&account_id);
        transport.set_expected_code("24680");
        transport.disable_two_step();

        transport.set_authentication_phone_number(&account_id, "+15550001111").await.unwrap();
        let code = transport.check_authentication_code(&account_id, "24680").await;
        assert_eq!(code.unwrap().state, TelegramAuthState::Ready);
        assert_eq!(adapter.list_chats(&account_id).await, Ok(synthetic_chats()));
    }

    #[tokio::test]
    async fn wrong_code_and_wrong_password_are_rejected_without_advancing() {
        let account_id = account("telegram-a");
        let (transport, adapter) = signed_out_adapter(&account_id);
        transport.set_expected_code("24680");
        transport.set_two_step_password("synthetic-2fa");
        transport.set_authentication_phone_number(&account_id, "+15550001111").await.unwrap();

        assert_eq!(
            transport.check_authentication_code(&account_id, "11111").await,
            Err(TelegramTransportError::TdlibErrorResponse)
        );
        // The adapter surfaces the rejection as a typed error, not a sign-in.
        assert_eq!(
            map_transport_error(TelegramTransportError::TdlibErrorResponse),
            AdapterError::InvalidResponse
        );
        assert_eq!(adapter.connect(&account_id).await, Ok(ConnectionState::AuthRequired));
        assert_eq!(adapter.list_chats(&account_id).await, Err(AdapterError::AuthRequired));

        // The user can retry at code entry; the password step is not skipped.
        let code = transport.check_authentication_code(&account_id, "24680").await;
        assert_eq!(code.unwrap().state, TelegramAuthState::WaitPassword);
        assert_eq!(
            transport
                .check_authentication_password(&account_id, &SecretValue::new("wrong").unwrap())
                .await,
            Err(TelegramTransportError::TdlibErrorResponse)
        );
        assert_eq!(adapter.list_chats(&account_id).await, Err(AdapterError::AuthRequired));
        let password = transport
            .check_authentication_password(&account_id, &SecretValue::new("synthetic-2fa").unwrap())
            .await;
        assert_eq!(password.unwrap().state, TelegramAuthState::Ready);
    }

    #[tokio::test]
    async fn registration_state_is_never_completed_or_treated_as_signed_in() {
        let account_id = account("telegram-a");
        let (transport, adapter) = signed_out_adapter(&account_id);
        transport.set_registration_required(true);
        transport.set_authentication_phone_number(&account_id, "+15550001111").await.unwrap();

        let code = transport.check_authentication_code(&account_id, "24680").await;
        assert_eq!(code.unwrap().state, TelegramAuthState::WaitRegistration);

        assert_eq!(adapter.connect(&account_id).await, Ok(ConnectionState::AuthRequired));
        assert_eq!(adapter.list_chats(&account_id).await, Err(AdapterError::AuthRequired));
        assert!(adapter.get_account_info(&account_id).await.is_err());
        // No other authorization input can move past registration.
        assert_eq!(
            transport
                .check_authentication_password(&account_id, &SecretValue::new("any").unwrap())
                .await,
            Err(TelegramTransportError::AuthorizationState(TelegramAuthState::WaitRegistration))
        );
        assert_eq!(
            transport.check_authentication_code(&account_id, "24680").await,
            Err(TelegramTransportError::AuthorizationState(TelegramAuthState::WaitRegistration))
        );
        assert!(transport.confirm_qr_login().is_err());
    }

    #[test]
    fn native_transport_never_sends_a_registration_request() {
        // WALL-E signs in to existing accounts only. The TDLib request that
        // creates an account must not appear in the native boundary.
        let native_source = include_str!("native.rs");
        let register_request = concat!("\"", "register", "User", "\"");
        assert!(!native_source.contains(register_request));
    }

    #[tokio::test]
    async fn qr_sign_in_then_lists_chats() {
        let account_id = account("telegram-a");
        let (transport, adapter) = signed_out_adapter(&account_id);
        transport.set_qr_link(Some("tg://login?token=synthetic".to_owned()));

        let qr = transport.request_qr_code_authentication(&account_id).await.unwrap();
        assert_eq!(qr.state, TelegramAuthState::WaitOtherDeviceConfirmation);
        assert!(qr.qr_link.is_some());
        assert_eq!(adapter.connect(&account_id).await, Ok(ConnectionState::AuthRequired));
        assert_eq!(adapter.list_chats(&account_id).await, Err(AdapterError::AuthRequired));

        transport.confirm_qr_login().unwrap();

        let snapshot = transport
            .initialize(
                &account_id,
                TelegramAccountSettings { api_id: 12345 },
                &SecretValue::new("synthetic-api-hash").unwrap(),
                &SecretValue::new("synthetic-db-key").unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(snapshot.state, TelegramAuthState::Ready);
        assert_eq!(snapshot.qr_link, None);
        assert_eq!(adapter.connect(&account_id).await, Ok(ConnectionState::Connected));
        assert_eq!(adapter.list_chats(&account_id).await, Ok(synthetic_chats()));
    }

    #[test]
    fn capabilities_are_explicit_and_invalid_api_ids_fail_closed() {
        assert_eq!(
            TelegramAdapter::<MockCredentialStore, MockTelegramTransport>::capabilities(),
            AdapterCapabilities { receive_updates: true, send_text: true, list_chats: true }
        );
        assert_eq!(
            TelegramAccountSettings { api_id: 0 }.validate(),
            Err(TelegramTransportError::InvalidResponse)
        );
    }

    #[test]
    fn secret_values_are_not_present_in_debuggable_transport_state() {
        let secret = SecretValue::new("synthetic-secret").unwrap();
        assert_eq!(format!("{secret:?}"), "SecretValue(REDACTED)");
        assert!(!format!("{secret:?}").contains("synthetic-secret"));
    }

    fn media_message(
        kind: TelegramMessageKind,
        file_id: i64,
        size: Option<u64>,
    ) -> TelegramMessage {
        TelegramMessage {
            message_id: RemoteId::new("900").unwrap(),
            chat_id: RemoteId::new("42").unwrap(),
            sender_id: RemoteId::new("7").unwrap(),
            text: MessageBody::new("[Media]").unwrap(),
            timestamp_ms: 1,
            outgoing: false,
            kind,
            media_name: Some("report.pdf".to_owned()),
            media: Some(TelegramMedia {
                file: Some(TelegramMediaFile { file_id, size_bytes: size }),
                mime_type: Some("audio/ogg".to_owned()),
                ..TelegramMedia::default()
            }),
            reply_to_message_id: None,
            mentions: TelegramMentions::default(),
        }
    }

    #[test]
    fn only_photos_and_audio_are_inline_and_only_documents_are_saved() {
        for kind in
            [TelegramMessageKind::Photo, TelegramMessageKind::Voice, TelegramMessageKind::Audio]
        {
            let plan =
                plan_media_download(&media_message(kind, 5, Some(10)), TelegramMediaUse::Inline)
                    .unwrap();
            assert_eq!(plan.file_id, 5);
            assert_eq!(plan.max_bytes, MAX_INLINE_MEDIA_BYTES);
            assert_eq!(
                plan_media_download(&media_message(kind, 5, None), TelegramMediaUse::Document),
                Err(TelegramTransportError::MediaUnavailable)
            );
        }
        for kind in [
            TelegramMessageKind::Video,
            TelegramMessageKind::VideoNote,
            TelegramMessageKind::Animation,
            TelegramMessageKind::Sticker,
            TelegramMessageKind::Text,
        ] {
            assert_eq!(
                plan_media_download(&media_message(kind, 5, None), TelegramMediaUse::Inline),
                Err(TelegramTransportError::MediaUnavailable)
            );
        }
        let document = plan_media_download(
            &media_message(TelegramMessageKind::Document, 6, None),
            TelegramMediaUse::Document,
        )
        .unwrap();
        assert_eq!(document.max_bytes, MAX_DOCUMENT_BYTES);
        assert_eq!(document.file_name.as_deref(), Some("report.pdf"));
    }

    #[test]
    fn oversized_or_missing_files_are_refused_before_download() {
        assert_eq!(
            plan_media_download(
                &media_message(TelegramMessageKind::Photo, 5, Some(MAX_INLINE_MEDIA_BYTES + 1)),
                TelegramMediaUse::Inline
            ),
            Err(TelegramTransportError::MediaTooLarge)
        );
        let mut message = media_message(TelegramMessageKind::Photo, 5, None);
        message.media = Some(TelegramMedia::default());
        assert_eq!(
            plan_media_download(&message, TelegramMediaUse::Inline),
            Err(TelegramTransportError::MediaUnavailable)
        );
    }

    #[tokio::test]
    async fn downloaded_photos_must_be_images_and_audio_keeps_a_safe_mime_type() {
        let transport = MockTelegramTransport::new(TelegramAuthState::Ready);
        let account_id = account("telegram-primary");
        transport.set_media_file(5, vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2]);
        transport.set_media_file(6, b"<html>not an image</html>".to_vec());
        transport.set_media_file(7, vec![1, 2, 3]);

        let photo = plan_media_download(
            &media_message(TelegramMessageKind::Photo, 5, None),
            TelegramMediaUse::Inline,
        )
        .unwrap();
        let content = download_planned_media(&transport, &account_id, &photo).await.unwrap();
        assert_eq!(content.mime_type, "image/jpeg");
        assert!(!format!("{content:?}").contains("255"));

        let fake = TelegramMediaPlan { file_id: 6, ..photo.clone() };
        assert_eq!(
            download_planned_media(&transport, &account_id, &fake).await,
            Err(TelegramTransportError::MediaUnavailable)
        );

        let mut voice_message = media_message(TelegramMessageKind::Voice, 7, None);
        voice_message.media.as_mut().unwrap().mime_type = Some("text/html".to_owned());
        let voice = plan_media_download(&voice_message, TelegramMediaUse::Inline).unwrap();
        let content = download_planned_media(&transport, &account_id, &voice).await.unwrap();
        assert_eq!(content.mime_type, "audio/ogg");
        assert_eq!(transport.downloaded_files(), vec![5, 6, 7]);
    }

    #[tokio::test]
    async fn downloads_larger_than_the_plan_limit_are_refused() {
        let transport = MockTelegramTransport::new(TelegramAuthState::Ready);
        transport.set_media_file(5, vec![0xFF; 64]);
        let plan = TelegramMediaPlan {
            kind: TelegramMessageKind::Document,
            file_id: 5,
            max_bytes: 32,
            declared_mime_type: None,
            file_name: None,
        };
        assert_eq!(
            download_planned_media(&transport, &account("telegram-primary"), &plan).await,
            Err(TelegramTransportError::MediaTooLarge)
        );
    }

    #[tokio::test]
    async fn chat_photos_download_only_small_images() {
        let transport = MockTelegramTransport::new(TelegramAuthState::Ready);
        let account_id = account("telegram-primary");
        let mut chat = TelegramChat {
            remote_chat_id: RemoteId::new("42").unwrap(),
            title: DisplayName::new("Friend").unwrap(),
            kind: ChatKind::Direct,
            unread_count: 0,
            photo: None,
        };
        assert_eq!(
            download_chat_photo(&transport, &account_id, &chat).await,
            Err(TelegramTransportError::MediaUnavailable)
        );
        chat.photo =
            Some(TelegramChatPhoto { small_file_id: 9, unique_id: None, minithumbnail: None });
        transport.set_media_file(9, vec![0xFF, 0xD8, 0xFF, 0xDB, 0]);
        let content = download_chat_photo(&transport, &account_id, &chat).await.unwrap();
        assert_eq!(content.mime_type, "image/jpeg");
        transport.set_media_file(9, b"not an image".to_vec());
        assert_eq!(
            download_chat_photo(&transport, &account_id, &chat).await,
            Err(TelegramTransportError::MediaUnavailable)
        );
        transport.set_media_file(9, vec![0xFF; (MAX_CHAT_PHOTO_BYTES + 1) as usize]);
        assert_eq!(
            download_chat_photo(&transport, &account_id, &chat).await,
            Err(TelegramTransportError::MediaTooLarge)
        );
    }

    #[test]
    fn notify_targets_accept_saved_messages_usernames_and_ids_only() {
        assert_eq!(TelegramNotifyTarget::parse(" me "), Ok(TelegramNotifyTarget::SavedMessages));
        assert_eq!(
            TelegramNotifyTarget::parse("@obiljon_dev"),
            Ok(TelegramNotifyTarget::Username("obiljon_dev".to_owned()))
        );
        assert_eq!(TelegramNotifyTarget::parse("123456"), Ok(TelegramNotifyTarget::UserId(123456)));
        for invalid in
            ["", "@ab", "@1abcde", "@bad-name", "-100123", "0", "https://t.me/x", "@a b cd"]
        {
            assert!(TelegramNotifyTarget::parse(invalid).is_err(), "{invalid}");
        }
    }
}

#[cfg(test)]
mod mention_tests {
    use super::*;

    #[test]
    fn mentions_count_utf16_units() {
        let (text, spans) = text_with_mentions(&[
            TelegramTextPart::Text("Salom 👋 "),
            TelegramTextPart::Mention { user_id: 11, name: "Aziz" },
            TelegramTextPart::Text(", "),
            TelegramTextPart::Mention { user_id: 12, name: "Dilnoza" },
            TelegramTextPart::Mention { user_id: 13, name: "" },
            TelegramTextPart::Text("!"),
        ]);
        assert_eq!(text, "Salom 👋 Aziz, Dilnoza!");
        // "Salom " is 6 units, the emoji 2, the space 1.
        assert_eq!(
            spans,
            vec![
                TelegramMentionSpan { offset: 9, length: 4, user_id: 11 },
                TelegramMentionSpan { offset: 15, length: 7, user_id: 12 },
            ]
        );
    }
}
