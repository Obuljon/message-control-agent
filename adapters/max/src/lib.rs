//! Restricted MAX Bot API adapter.
//!
//! The adapter intentionally supports only bot authorization, text sending,
//! and development long polling. Production inbound delivery requires a
//! separately approved HTTPS webhook relay and is therefore disabled here.

use std::sync::Arc;

use async_trait::async_trait;
use reqwest::header::{AUTHORIZATION, RETRY_AFTER};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use wall_e_core::events::{InboundEvent, SyncCursor};
use wall_e_core::ids::{AccountId, Cursor, RemoteId, StreamId};
use wall_e_core::models::{Platform, RemoteTarget};
use wall_e_core::value_objects::UtcTimestamp;
use wall_e_core::{CredentialKey, CredentialStore, SecretValue};
use wall_e_runtime::{
    AdapterCapabilities, AdapterError, AuthorizedSend, ConnectionState, IncomingUpdate,
    MessengerAdapter, SendReceipt,
};

const API_BASE: &str = "https://platform-api2.max.ru";
const MAX_TEXT_CHARS: usize = 4_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaxInboundMode {
    Disabled,
    DevelopmentLongPolling,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaxBot {
    pub user_id: i64,
    #[serde(default)]
    pub is_bot: bool,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaxSendResponse {
    pub remote_message_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MaxUpdate {
    pub update_type: String,
    pub timestamp_ms: i64,
    pub chat_id: Option<String>,
    pub sender_id: Option<String>,
    pub message_id: Option<String>,
    pub text: Option<String>,
    pub payload: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MaxUpdatePage {
    pub updates: Vec<MaxUpdate>,
    pub marker: Option<String>,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MaxTransportError {
    #[error("MAX authorization failed")]
    Auth,
    #[error("MAX permission was denied")]
    Forbidden,
    #[error("MAX request was rate limited")]
    RateLimited { retry_after_seconds: Option<u64> },
    #[error("MAX request timed out")]
    Timeout,
    #[error("MAX network request failed")]
    Network,
    #[error("MAX response was invalid")]
    InvalidResponse,
    #[error("MAX service returned an error")]
    Server,
    #[error("MAX operation is not supported")]
    Unsupported,
}

#[async_trait]
pub trait MaxTransport: Send + Sync {
    async fn get_me(&self, token: &SecretValue) -> Result<MaxBot, MaxTransportError>;
    async fn send_text(
        &self,
        token: &SecretValue,
        target: &RemoteTarget,
        text: &str,
    ) -> Result<MaxSendResponse, MaxTransportError>;
    async fn poll_updates(
        &self,
        token: &SecretValue,
        marker: Option<&Cursor>,
    ) -> Result<MaxUpdatePage, MaxTransportError>;
}

#[derive(Clone)]
pub struct ReqwestMaxTransport {
    client: reqwest::Client,
    base_url: String,
}

impl Default for ReqwestMaxTransport {
    fn default() -> Self {
        Self {
            client: reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(10))
                .timeout(std::time::Duration::from_secs(60))
                .build()
                .expect("static MAX HTTP client configuration is valid"),
            base_url: API_BASE.to_owned(),
        }
    }
}

impl ReqwestMaxTransport {
    fn auth_request(
        &self,
        method: reqwest::Method,
        path: &str,
        token: &SecretValue,
    ) -> reqwest::RequestBuilder {
        self.client
            .request(method, format!("{}{path}", self.base_url))
            .header(AUTHORIZATION, token.expose())
    }
}

#[async_trait]
impl MaxTransport for ReqwestMaxTransport {
    async fn get_me(&self, token: &SecretValue) -> Result<MaxBot, MaxTransportError> {
        let response = self
            .auth_request(reqwest::Method::GET, "/me", token)
            .send()
            .await
            .map_err(map_reqwest_error)?;
        ensure_success(&response)?;
        response.json().await.map_err(|_| MaxTransportError::InvalidResponse)
    }

    async fn send_text(
        &self,
        token: &SecretValue,
        target: &RemoteTarget,
        text: &str,
    ) -> Result<MaxSendResponse, MaxTransportError> {
        let query = match target {
            RemoteTarget::User(id) => [("user_id", id.as_str())],
            RemoteTarget::Chat(id) => [("chat_id", id.as_str())],
        };
        let response = self
            .auth_request(reqwest::Method::POST, "/messages", token)
            .query(&query)
            .json(&json!({ "text": text }))
            .send()
            .await
            .map_err(map_reqwest_error)?;
        ensure_success(&response)?;
        let body: Value = response.json().await.map_err(|_| MaxTransportError::InvalidResponse)?;
        Ok(MaxSendResponse { remote_message_id: find_message_id(&body) })
    }

    async fn poll_updates(
        &self,
        token: &SecretValue,
        marker: Option<&Cursor>,
    ) -> Result<MaxUpdatePage, MaxTransportError> {
        let response = self
            .auth_request(reqwest::Method::GET, "/updates", token)
            .query(&marker.map(|value| [("marker", value.as_str())]))
            .send()
            .await
            .map_err(map_reqwest_error)?;
        ensure_success(&response)?;
        let body: Value = response.json().await.map_err(|_| MaxTransportError::InvalidResponse)?;
        parse_update_page(body)
    }
}

fn ensure_success(response: &reqwest::Response) -> Result<(), MaxTransportError> {
    match response.status().as_u16() {
        200..=299 => Ok(()),
        401 => Err(MaxTransportError::Auth),
        403 => Err(MaxTransportError::Forbidden),
        429 => Err(MaxTransportError::RateLimited {
            retry_after_seconds: response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse().ok()),
        }),
        500..=599 => Err(MaxTransportError::Server),
        _ => Err(MaxTransportError::InvalidResponse),
    }
}

fn map_reqwest_error(error: reqwest::Error) -> MaxTransportError {
    if error.is_timeout() {
        MaxTransportError::Timeout
    } else if error.is_connect() {
        MaxTransportError::Network
    } else {
        MaxTransportError::InvalidResponse
    }
}

fn parse_update_page(body: Value) -> Result<MaxUpdatePage, MaxTransportError> {
    let object = body.as_object().ok_or(MaxTransportError::InvalidResponse)?;
    let marker = object.get("marker").and_then(Value::as_str).map(ToOwned::to_owned);
    let raw_updates = object
        .get("updates")
        .and_then(Value::as_array)
        .ok_or(MaxTransportError::InvalidResponse)?;
    raw_updates
        .iter()
        .map(parse_update)
        .collect::<Result<Vec<_>, _>>()
        .map(|updates| MaxUpdatePage { updates, marker })
}

fn parse_update(value: &Value) -> Result<MaxUpdate, MaxTransportError> {
    let object = value.as_object().ok_or(MaxTransportError::InvalidResponse)?;
    let update_type = object
        .get("update_type")
        .or_else(|| object.get("type"))
        .and_then(Value::as_str)
        .ok_or(MaxTransportError::InvalidResponse)?
        .to_owned();
    let timestamp_ms = object
        .get("timestamp")
        .and_then(Value::as_i64)
        .ok_or(MaxTransportError::InvalidResponse)?;
    let message = object.get("message");
    let chat_id = object.get("chat_id").and_then(as_string).or_else(|| {
        message.and_then(|value| value.pointer("/recipient/chat_id")).and_then(as_string)
    });
    let sender_id = value
        .pointer("/user/user_id")
        .and_then(as_string)
        .or_else(|| message.and_then(|value| value.pointer("/sender/user_id")).and_then(as_string));
    let message_id = message
        .and_then(|value| value.pointer("/body/mid"))
        .and_then(as_string)
        .or_else(|| message.and_then(|value| value.get("mid")).and_then(as_string));
    let text = message
        .and_then(|value| value.pointer("/body/text"))
        .and_then(Value::as_str)
        .or_else(|| message.and_then(|value| value.get("text")).and_then(Value::as_str))
        .map(ToOwned::to_owned);
    Ok(MaxUpdate {
        update_type,
        timestamp_ms,
        chat_id,
        sender_id,
        message_id,
        text,
        payload: value.clone(),
    })
}

fn as_string(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(ToOwned::to_owned)
        .or_else(|| value.as_i64().map(|number| number.to_string()))
}

fn find_message_id(value: &Value) -> Option<String> {
    value
        .pointer("/message/body/mid")
        .and_then(as_string)
        .or_else(|| value.pointer("/body/mid").and_then(as_string))
}

pub struct MaxAdapter<S, T> {
    credentials: Arc<S>,
    transport: Arc<T>,
    inbound_mode: MaxInboundMode,
}

impl<S, T> MaxAdapter<S, T> {
    pub fn new(credentials: Arc<S>, transport: Arc<T>, inbound_mode: MaxInboundMode) -> Self {
        Self { credentials, transport, inbound_mode }
    }

    pub fn production(credentials: Arc<S>, transport: Arc<T>) -> Self {
        Self::new(credentials, transport, MaxInboundMode::Disabled)
    }
}

impl<S, T> MaxAdapter<S, T>
where
    S: CredentialStore,
    T: MaxTransport,
{
    fn credential_key(account_id: &AccountId) -> Result<CredentialKey, AdapterError> {
        CredentialKey::new(format!("max:account:{account_id}"))
            .map_err(|_| AdapterError::AuthRequired)
    }

    fn token(&self, account_id: &AccountId) -> Result<SecretValue, AdapterError> {
        let key = Self::credential_key(account_id)?;
        self.credentials.retrieve(&key).map_err(|error| match error {
            wall_e_core::CredentialError::NotFound => AdapterError::AuthRequired,
            wall_e_core::CredentialError::Unavailable => AdapterError::Failure,
            _ => AdapterError::AuthRequired,
        })
    }
}

#[async_trait]
impl<S, T> MessengerAdapter for MaxAdapter<S, T>
where
    S: CredentialStore + 'static,
    T: MaxTransport + 'static,
{
    fn platform(&self) -> Platform {
        Platform::Max
    }

    fn capabilities(&self) -> AdapterCapabilities {
        AdapterCapabilities {
            receive_updates: self.inbound_mode == MaxInboundMode::DevelopmentLongPolling,
            send_text: true,
            list_chats: false,
        }
    }

    async fn connect(&self, account_id: &AccountId) -> Result<ConnectionState, AdapterError> {
        let bot =
            self.transport.get_me(&self.token(account_id)?).await.map_err(map_transport_error)?;
        if !bot.is_bot {
            return Err(AdapterError::PermissionDenied);
        }
        Ok(ConnectionState::Connected)
    }

    async fn disconnect(&self, _account_id: &AccountId) -> Result<(), AdapterError> {
        Ok(())
    }

    async fn poll_updates(
        &self,
        account_id: &AccountId,
        cursor: Option<&Cursor>,
    ) -> Result<Vec<IncomingUpdate>, AdapterError> {
        if self.inbound_mode != MaxInboundMode::DevelopmentLongPolling {
            return Err(AdapterError::UnsupportedCapability("receive_updates"));
        }
        let page = self
            .transport
            .poll_updates(&self.token(account_id)?, cursor)
            .await
            .map_err(map_transport_error)?;
        let received_at = UtcTimestamp::parse(
            &OffsetDateTime::now_utc()
                .format(&Rfc3339)
                .map_err(|_| AdapterError::InvalidResponse)?,
        )
        .map_err(|_| AdapterError::InvalidResponse)?;
        let next_cursor = page
            .marker
            .map(|marker| {
                Ok(SyncCursor {
                    account_id: account_id.clone(),
                    stream: StreamId::new("max:updates")
                        .map_err(|_| AdapterError::InvalidResponse)?,
                    cursor: Cursor::new(marker).map_err(|_| AdapterError::InvalidResponse)?,
                    updated_at: received_at.clone(),
                })
            })
            .transpose()?;
        page.updates
            .into_iter()
            .filter(|update| update.update_type == "message_created")
            .map(|update| {
                let event_id =
                    update.message_id.clone().map(|id| format!("max:message:{id}")).unwrap_or_else(
                        || {
                            format!(
                                "max:{}:{}:{}",
                                update.update_type,
                                update.timestamp_ms,
                                update.chat_id.as_deref().unwrap_or("unknown")
                            )
                        },
                    );
                Ok(IncomingUpdate {
                    event: InboundEvent {
                        account_id: account_id.clone(),
                        remote_event_id: RemoteId::new(event_id)
                            .map_err(|_| AdapterError::InvalidResponse)?,
                        normalized_payload: update.payload,
                        received_at: received_at.clone(),
                    },
                    message: None,
                    cursor: next_cursor.clone(),
                })
            })
            .collect()
    }

    async fn send_text(&self, request: &AuthorizedSend) -> Result<SendReceipt, AdapterError> {
        if request.body.as_str().chars().count() > MAX_TEXT_CHARS {
            return Err(AdapterError::InvalidResponse);
        }
        self.transport
            .send_text(
                &self.token(&request.account_id)?,
                &request.remote_target,
                request.body.as_str(),
            )
            .await
            .map_err(map_send_error)
            .map(|_| SendReceipt::Accepted)
    }
}

fn map_transport_error(error: MaxTransportError) -> AdapterError {
    match error {
        MaxTransportError::Auth => AdapterError::AuthRequired,
        MaxTransportError::Forbidden => AdapterError::PermissionDenied,
        MaxTransportError::RateLimited { retry_after_seconds } => {
            AdapterError::RateLimited { retry_after_seconds }
        }
        MaxTransportError::Timeout | MaxTransportError::Network => AdapterError::Network,
        MaxTransportError::InvalidResponse | MaxTransportError::Server => {
            AdapterError::InvalidResponse
        }
        MaxTransportError::Unsupported => AdapterError::UnsupportedCapability("MAX operation"),
    }
}

fn map_send_error(error: MaxTransportError) -> AdapterError {
    match error {
        MaxTransportError::Timeout | MaxTransportError::Network | MaxTransportError::Server => {
            AdapterError::UnknownDelivery
        }
        other => map_transport_error(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use wall_e_core::models::RemoteTarget;
    use wall_e_core::{CredentialKey, CredentialStore, MessageBody, RemoteId};
    use wall_e_platform::MockCredentialStore;

    #[derive(Default)]
    struct FakeTransport {
        sent: Mutex<Vec<(RemoteTarget, String)>>,
    }

    #[async_trait]
    impl MaxTransport for FakeTransport {
        async fn get_me(&self, _token: &SecretValue) -> Result<MaxBot, MaxTransportError> {
            Ok(MaxBot {
                user_id: 1,
                is_bot: true,
                name: Some("Synthetic MAX Bot".to_owned()),
                username: None,
            })
        }
        async fn send_text(
            &self,
            _token: &SecretValue,
            target: &RemoteTarget,
            text: &str,
        ) -> Result<MaxSendResponse, MaxTransportError> {
            self.sent.lock().unwrap().push((target.clone(), text.to_owned()));
            Ok(MaxSendResponse { remote_message_id: Some("mid-1".to_owned()) })
        }
        async fn poll_updates(
            &self,
            _token: &SecretValue,
            _marker: Option<&Cursor>,
        ) -> Result<MaxUpdatePage, MaxTransportError> {
            Ok(MaxUpdatePage {
                updates: vec![
                    parse_update(&json!({
                        "update_type": "message_created", "timestamp": 1, "chat_id": 99,
                        "message": {"body": {"mid": "m-1", "text": "hello"}}
                    }))
                    .unwrap(),
                ],
                marker: Some("next".to_owned()),
            })
        }
    }

    fn account() -> AccountId {
        AccountId::new("max-account").unwrap()
    }

    fn store_token(store: &MockCredentialStore) {
        let key = CredentialKey::new("max:account:max-account").unwrap();
        store.create(&key, &SecretValue::new("synthetic-token").unwrap()).unwrap();
    }

    #[tokio::test]
    async fn connect_requires_a_stored_bot_credential() {
        let store = Arc::new(MockCredentialStore::new());
        let adapter = MaxAdapter::production(store, Arc::new(FakeTransport::default()));
        assert_eq!(adapter.connect(&account()).await, Err(AdapterError::AuthRequired));
    }

    #[tokio::test]
    async fn send_uses_explicit_remote_target_and_never_returns_the_token() {
        let store = Arc::new(MockCredentialStore::new());
        store_token(&store);
        let transport = Arc::new(FakeTransport::default());
        let adapter = MaxAdapter::production(store, transport.clone());
        let request = AuthorizedSend {
            account_id: account(),
            chat_id: wall_e_core::ChatId::new("chat-1").unwrap(),
            recipient_id: wall_e_core::IdentityId::new("identity-1").unwrap(),
            remote_target: RemoteTarget::User(RemoteId::new("42").unwrap()),
            body: MessageBody::new("synthetic message").unwrap(),
            outbox: serde_json::from_value(json!({
                "id": "outbox-1", "account_id": "max-account", "chat_id": "chat-1",
                "idempotency_key": "key", "payload": {}, "state": "pending", "attempts": 0,
                "available_at": "2026-12-06T00:00:00Z", "created_at": "2026-12-06T00:00:00Z"
            }))
            .unwrap(),
            permission: wall_e_core::PermissionRequest {
                target: wall_e_core::TargetScope {
                    account_id: account(),
                    chat_id: wall_e_core::ChatId::new("chat-1").unwrap(),
                    recipient_id: wall_e_core::IdentityId::new("identity-1").unwrap(),
                },
                operation: wall_e_core::AutomationOperation::AutomatedSend,
                expected_generation: 0,
                platform_capability: true,
            },
        };
        assert_eq!(adapter.send_text(&request).await, Ok(SendReceipt::Accepted));
        assert_eq!(
            transport.sent.lock().unwrap()[0].0,
            RemoteTarget::User(RemoteId::new("42").unwrap())
        );
    }

    #[tokio::test]
    async fn production_inbound_is_disabled_and_dev_polling_normalizes_events() {
        let store = Arc::new(MockCredentialStore::new());
        store_token(&store);
        let transport = Arc::new(FakeTransport::default());
        let production = MaxAdapter::production(store.clone(), transport.clone());
        assert!(matches!(
            production.poll_updates(&account(), None).await,
            Err(AdapterError::UnsupportedCapability("receive_updates"))
        ));
        let development = MaxAdapter::new(store, transport, MaxInboundMode::DevelopmentLongPolling);
        let updates = development.poll_updates(&account(), None).await.unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].event.remote_event_id.as_str(), "max:message:m-1");
        assert_eq!(updates[0].cursor.as_ref().unwrap().cursor.as_str(), "next");
    }

    #[test]
    fn malformed_updates_fail_closed() {
        assert_eq!(
            parse_update_page(json!({"updates": [{}]})),
            Err(MaxTransportError::InvalidResponse)
        );
    }

    #[test]
    fn send_transport_ambiguity_is_not_auto_retried() {
        assert_eq!(map_send_error(MaxTransportError::Timeout), AdapterError::UnknownDelivery);
        assert_eq!(
            map_send_error(MaxTransportError::RateLimited { retry_after_seconds: Some(2) }),
            AdapterError::RateLimited { retry_after_seconds: Some(2) }
        );
    }
}
