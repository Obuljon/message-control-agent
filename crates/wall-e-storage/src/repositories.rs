use sqlx::{FromRow, Sqlite, SqlitePool, Transaction};

use wall_e_core::events::{EventDisposition, InboundEvent, SyncCursor};
use wall_e_core::ids::{AccountId, ChatId};
use wall_e_core::models::{Account, AuditEvent, Chat, OutboxItem, UnifiedMessage};
use wall_e_core::policy::{ChatPolicy, TargetScope};
use wall_e_core::ports::{
    AccountRepository, AuditRepository, ChatRepository, EventRepository, MessageRepository,
    OutboxRepository, PolicyRepository,
};
use wall_e_core::value_objects::{DisplayName, MessageBody, UtcTimestamp};
use wall_e_core::{PortError, PortResult};

#[derive(Clone)]
pub struct SqliteRepositories {
    pool: SqlitePool,
}

impl SqliteRepositories {
    pub(crate) fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    fn map_db_error(_: sqlx::Error) -> PortError {
        PortError::Internal
    }

    async fn ensure_chat_account(
        transaction: &mut Transaction<'_, Sqlite>,
        chat_id: &ChatId,
        account_id: &AccountId,
    ) -> PortResult<()> {
        let row = sqlx::query_scalar::<_, String>("SELECT account_id FROM chats WHERE id = ?")
            .bind(chat_id.as_str())
            .fetch_optional(&mut **transaction)
            .await
            .map_err(Self::map_db_error)?;
        match row {
            Some(owner) if owner == account_id.as_str() => Ok(()),
            Some(_) => Err(PortError::Conflict),
            None => Err(PortError::NotFound),
        }
    }

    async fn insert_message_in(
        transaction: &mut Transaction<'_, Sqlite>,
        message: &UnifiedMessage,
    ) -> PortResult<()> {
        Self::ensure_chat_account(transaction, &message.chat_id, &message.account_id).await?;
        sqlx::query(
            "INSERT INTO messages (
                id, account_id, chat_id, remote_message_id, sender_identity,
                recipient_identity, body, direction, source_timestamp,
                local_received_at, reply_to_remote_id, origin, delivery_state
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(message.id.as_str())
        .bind(message.account_id.as_str())
        .bind(message.chat_id.as_str())
        .bind(message.remote_message_id.as_ref().map(ToString::to_string))
        .bind(message.sender_identity.as_str())
        .bind(message.recipient_identity.as_ref().map(ToString::to_string))
        .bind(message.body.as_str())
        .bind(format_enum(message.direction))
        .bind(message.source_timestamp.as_str())
        .bind(message.local_received_at.as_str())
        .bind(message.reply_to_remote_id.as_ref().map(ToString::to_string))
        .bind(format_enum(message.origin))
        .bind(format_enum(message.delivery_state))
        .execute(&mut **transaction)
        .await
        .map_err(|error| {
            if is_constraint(&error) { PortError::Conflict } else { Self::map_db_error(error) }
        })?;
        Ok(())
    }

    async fn load_message_row(&self, row: MessageRow) -> PortResult<UnifiedMessage> {
        row.try_into()
    }
}

#[allow(async_fn_in_trait)]
impl AccountRepository for SqliteRepositories {
    async fn insert_account(&self, account: &Account) -> PortResult<()> {
        sqlx::query(
            "INSERT INTO accounts (
                id, platform, account_kind, remote_id, credential_ref,
                state, capabilities_json, created_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(account.id.as_str())
        .bind(format_enum(account.platform))
        .bind(format_enum(account.account_kind))
        .bind(account.remote_id.as_str())
        .bind(account.credential_ref.as_deref())
        .bind(format_enum(account.state))
        .bind(serde_json::to_string(&account.capabilities).map_err(|_| PortError::Internal)?)
        .bind(account.created_at.as_str())
        .execute(&self.pool)
        .await
        .map_err(|error| {
            if is_constraint(&error) { PortError::Conflict } else { Self::map_db_error(error) }
        })?;
        Ok(())
    }

    async fn load_account(&self, account_id: &AccountId) -> PortResult<Option<Account>> {
        let row = sqlx::query_as::<_, AccountRow>(
            "SELECT id, platform, account_kind, remote_id, credential_ref, state,
                    capabilities_json, created_at
             FROM accounts WHERE id = ?",
        )
        .bind(account_id.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        row.map(TryInto::try_into).transpose()
    }
}

#[allow(async_fn_in_trait)]
impl ChatRepository for SqliteRepositories {
    async fn insert_chat(&self, chat: &Chat) -> PortResult<()> {
        let account_exists = sqlx::query_scalar::<_, i64>("SELECT 1 FROM accounts WHERE id = ?")
            .bind(chat.account_id.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(Self::map_db_error)?
            .is_some();
        if !account_exists {
            return Err(PortError::NotFound);
        }
        sqlx::query(
            "INSERT INTO chats (id, account_id, remote_chat_id, title, kind, updated_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(chat.id.as_str())
        .bind(chat.account_id.as_str())
        .bind(chat.remote_chat_id.as_str())
        .bind(chat.title.as_str())
        .bind(format_enum(chat.kind))
        .bind(chat.updated_at.as_str())
        .execute(&self.pool)
        .await
        .map_err(|error| {
            if is_constraint(&error) { PortError::Conflict } else { Self::map_db_error(error) }
        })?;
        Ok(())
    }

    async fn load_chat(&self, chat_id: &ChatId) -> PortResult<Option<Chat>> {
        let row = sqlx::query_as::<_, ChatRow>(
            "SELECT id, account_id, remote_chat_id, title, kind, updated_at
             FROM chats WHERE id = ?",
        )
        .bind(chat_id.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        row.map(TryInto::try_into).transpose()
    }
}

#[allow(async_fn_in_trait)]
impl MessageRepository for SqliteRepositories {
    async fn insert_message(&self, message: &UnifiedMessage) -> PortResult<()> {
        let mut transaction = self.pool.begin().await.map_err(Self::map_db_error)?;
        Self::insert_message_in(&mut transaction, message).await?;
        transaction.commit().await.map_err(Self::map_db_error)
    }

    async fn list_messages(&self, chat_id: &ChatId) -> PortResult<Vec<UnifiedMessage>> {
        let rows = sqlx::query_as::<_, MessageRow>(
            "SELECT id, account_id, chat_id, remote_message_id, sender_identity,
                    recipient_identity, body, direction, source_timestamp,
                    local_received_at, reply_to_remote_id, origin, delivery_state
             FROM messages WHERE chat_id = ? ORDER BY local_received_at, id",
        )
        .bind(chat_id.as_str())
        .fetch_all(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        let mut messages = Vec::with_capacity(rows.len());
        for row in rows {
            messages.push(self.load_message_row(row).await?);
        }
        Ok(messages)
    }
}

#[allow(async_fn_in_trait)]
impl EventRepository for SqliteRepositories {
    async fn persist_inbound_event(
        &self,
        event: &InboundEvent,
        message: Option<&UnifiedMessage>,
        cursor: Option<&SyncCursor>,
    ) -> PortResult<EventDisposition> {
        event.validate()?;
        if let Some(message) = message {
            if message.account_id != event.account_id {
                return Err(PortError::Conflict);
            }
        }
        if let Some(cursor) = cursor {
            if cursor.account_id != event.account_id {
                return Err(PortError::Conflict);
            }
        }

        let mut transaction = self.pool.begin().await.map_err(Self::map_db_error)?;
        let result = sqlx::query(
            "INSERT INTO inbound_events (account_id, remote_event_id, normalized_payload, received_at)
             VALUES (?, ?, ?, ?)
             ON CONFLICT(account_id, remote_event_id) DO NOTHING",
        )
        .bind(event.account_id.as_str())
        .bind(event.remote_event_id.as_str())
        .bind(serde_json::to_string(&event.normalized_payload).map_err(|_| PortError::Internal)?)
        .bind(event.received_at.as_str())
        .execute(&mut *transaction)
        .await
        .map_err(Self::map_db_error)?;
        if result.rows_affected() == 0 {
            transaction.rollback().await.map_err(Self::map_db_error)?;
            return Ok(EventDisposition::Duplicate);
        }

        if let Some(message) = message {
            Self::insert_message_in(&mut transaction, message).await?;
        }
        if let Some(cursor) = cursor {
            sqlx::query(
                "INSERT INTO sync_cursors (account_id, stream, cursor, updated_at)
                 VALUES (?, ?, ?, ?)
                 ON CONFLICT(account_id, stream) DO UPDATE SET cursor = excluded.cursor,
                    updated_at = excluded.updated_at",
            )
            .bind(cursor.account_id.as_str())
            .bind(cursor.stream.as_str())
            .bind(cursor.cursor.as_str())
            .bind(cursor.updated_at.as_str())
            .execute(&mut *transaction)
            .await
            .map_err(Self::map_db_error)?;
        }
        transaction.commit().await.map_err(Self::map_db_error)?;
        Ok(EventDisposition::Inserted)
    }
}

#[allow(async_fn_in_trait)]
impl PolicyRepository for SqliteRepositories {
    async fn upsert_policy(&self, policy: &ChatPolicy) -> PortResult<()> {
        let target = &policy.target;
        ensure_chat_account_with_pool(&self.pool, &target.chat_id, &target.account_id).await?;
        sqlx::query(
            "INSERT INTO chat_policies (
                account_id, chat_id, recipient_id, enabled, mode, consent_status,
                policy_generation, allowed_operations_json, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(account_id, chat_id, recipient_id) DO UPDATE SET
                enabled = excluded.enabled, mode = excluded.mode,
                consent_status = excluded.consent_status,
                policy_generation = excluded.policy_generation,
                allowed_operations_json = excluded.allowed_operations_json,
                updated_at = excluded.updated_at",
        )
        .bind(target.account_id.as_str())
        .bind(target.chat_id.as_str())
        .bind(target.recipient_id.as_str())
        .bind(policy.enabled)
        .bind(format_enum(policy.mode))
        .bind(format_enum(policy.consent_status))
        .bind(policy.policy_generation as i64)
        .bind(serde_json::to_string(&policy.allowed_operations).map_err(|_| PortError::Internal)?)
        .bind(policy.updated_at.as_str())
        .execute(&self.pool)
        .await
        .map_err(|error| {
            if is_constraint(&error) { PortError::Conflict } else { Self::map_db_error(error) }
        })?;
        Ok(())
    }

    async fn load_policy(&self, target: &TargetScope) -> PortResult<Option<ChatPolicy>> {
        let row = sqlx::query_as::<_, PolicyRow>(
            "SELECT account_id, chat_id, recipient_id, enabled, mode, consent_status,
                    policy_generation, allowed_operations_json, updated_at
             FROM chat_policies
             WHERE account_id = ? AND chat_id = ? AND recipient_id = ?",
        )
        .bind(target.account_id.as_str())
        .bind(target.chat_id.as_str())
        .bind(target.recipient_id.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        row.map(TryInto::try_into).transpose()
    }
}

#[allow(async_fn_in_trait)]
impl OutboxRepository for SqliteRepositories {
    async fn enqueue(&self, item: &OutboxItem) -> PortResult<bool> {
        ensure_chat_account_with_pool(&self.pool, &item.chat_id, &item.account_id).await?;
        let result = sqlx::query("INSERT INTO outbox (id, account_id, chat_id, idempotency_key, payload_json, state, attempts, available_at, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(idempotency_key) DO NOTHING")
            .bind(item.id.as_str()).bind(item.account_id.as_str()).bind(item.chat_id.as_str())
            .bind(&item.idempotency_key).bind(serde_json::to_string(&item.payload).map_err(|_| PortError::Internal)?)
            .bind(&item.state).bind(i64::from(item.attempts)).bind(item.available_at.as_str()).bind(item.created_at.as_str())
            .execute(&self.pool).await.map_err(Self::map_db_error)?;
        Ok(result.rows_affected() == 1)
    }
}

#[allow(async_fn_in_trait)]
impl AuditRepository for SqliteRepositories {
    async fn append(&self, event: &AuditEvent) -> PortResult<()> {
        sqlx::query("INSERT INTO audit_events (id, account_id, chat_id, action, decision, reason, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)")
            .bind(event.id.as_str()).bind(event.account_id.as_ref().map(ToString::to_string))
            .bind(event.chat_id.as_ref().map(ToString::to_string)).bind(&event.action)
            .bind(&event.decision).bind(event.reason.as_deref()).bind(event.created_at.as_str())
            .execute(&self.pool).await.map_err(|error| if is_constraint(&error) { PortError::Conflict } else { Self::map_db_error(error) })?;
        Ok(())
    }
}

async fn ensure_chat_account_with_pool(
    pool: &SqlitePool,
    chat_id: &ChatId,
    account_id: &AccountId,
) -> PortResult<()> {
    let row = sqlx::query_scalar::<_, String>("SELECT account_id FROM chats WHERE id = ?")
        .bind(chat_id.as_str())
        .fetch_optional(pool)
        .await
        .map_err(SqliteRepositories::map_db_error)?;
    match row {
        Some(owner) if owner == account_id.as_str() => Ok(()),
        Some(_) => Err(PortError::Conflict),
        None => Err(PortError::NotFound),
    }
}

fn is_constraint(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(database_error) if database_error.is_unique_violation() || database_error.is_foreign_key_violation())
}

fn format_enum<T: std::fmt::Debug>(value: T) -> String {
    format!("{value:?}").to_ascii_lowercase()
}

#[derive(Debug, FromRow)]
struct AccountRow {
    id: String,
    platform: String,
    account_kind: String,
    remote_id: String,
    credential_ref: Option<String>,
    state: String,
    capabilities_json: String,
    created_at: String,
}

impl TryFrom<AccountRow> for wall_e_core::models::Account {
    type Error = PortError;

    fn try_from(row: AccountRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id.parse()?,
            platform: parse_enum(&row.platform)?,
            account_kind: parse_enum(&row.account_kind)?,
            remote_id: row.remote_id.parse()?,
            credential_ref: row.credential_ref,
            state: parse_enum(&row.state)?,
            capabilities: serde_json::from_str(&row.capabilities_json)
                .map_err(|_| PortError::Internal)?,
            created_at: UtcTimestamp::parse(&row.created_at).map_err(PortError::Domain)?,
        })
    }
}

#[derive(Debug, FromRow)]
struct ChatRow {
    id: String,
    account_id: String,
    remote_chat_id: String,
    title: String,
    kind: String,
    updated_at: String,
}

impl TryFrom<ChatRow> for Chat {
    type Error = PortError;

    fn try_from(row: ChatRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id.parse()?,
            account_id: row.account_id.parse()?,
            remote_chat_id: row.remote_chat_id.parse()?,
            title: DisplayName::new(row.title).map_err(PortError::Domain)?,
            kind: parse_enum(&row.kind)?,
            updated_at: UtcTimestamp::parse(&row.updated_at).map_err(PortError::Domain)?,
        })
    }
}

#[derive(Debug, FromRow)]
struct MessageRow {
    id: String,
    account_id: String,
    chat_id: String,
    remote_message_id: Option<String>,
    sender_identity: String,
    recipient_identity: Option<String>,
    body: String,
    direction: String,
    source_timestamp: String,
    local_received_at: String,
    reply_to_remote_id: Option<String>,
    origin: String,
    delivery_state: String,
}

impl TryFrom<MessageRow> for UnifiedMessage {
    type Error = PortError;

    fn try_from(row: MessageRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id.parse()?,
            account_id: row.account_id.parse()?,
            chat_id: row.chat_id.parse()?,
            remote_message_id: row.remote_message_id.map(|value| value.parse()).transpose()?,
            sender_identity: row.sender_identity.parse()?,
            recipient_identity: row.recipient_identity.map(|value| value.parse()).transpose()?,
            body: MessageBody::new(row.body).map_err(PortError::Domain)?,
            direction: parse_enum(&row.direction)?,
            source_timestamp: UtcTimestamp::parse(&row.source_timestamp)
                .map_err(PortError::Domain)?,
            local_received_at: UtcTimestamp::parse(&row.local_received_at)
                .map_err(PortError::Domain)?,
            reply_to_remote_id: row.reply_to_remote_id.map(|value| value.parse()).transpose()?,
            origin: parse_enum(&row.origin)?,
            delivery_state: parse_enum(&row.delivery_state)?,
        })
    }
}

#[derive(Debug, FromRow)]
struct PolicyRow {
    account_id: String,
    chat_id: String,
    recipient_id: String,
    enabled: bool,
    mode: String,
    consent_status: String,
    policy_generation: i64,
    allowed_operations_json: String,
    updated_at: String,
}

impl TryFrom<PolicyRow> for ChatPolicy {
    type Error = PortError;

    fn try_from(row: PolicyRow) -> Result<Self, Self::Error> {
        Ok(Self {
            target: wall_e_core::policy::TargetScope {
                account_id: row.account_id.parse()?,
                chat_id: row.chat_id.parse()?,
                recipient_id: row.recipient_id.parse()?,
            },
            enabled: row.enabled,
            mode: parse_enum(&row.mode)?,
            consent_status: parse_enum(&row.consent_status)?,
            policy_generation: u64::try_from(row.policy_generation)
                .map_err(|_| PortError::Internal)?,
            allowed_operations: serde_json::from_str(&row.allowed_operations_json)
                .map_err(|_| PortError::Internal)?,
            updated_at: UtcTimestamp::parse(&row.updated_at).map_err(PortError::Domain)?,
        })
    }
}

fn parse_enum<T>(value: &str) -> PortResult<T>
where
    T: serde::de::DeserializeOwned,
{
    serde_json::from_value(serde_json::Value::String(value.to_owned()))
        .map_err(|_| PortError::Internal)
}
