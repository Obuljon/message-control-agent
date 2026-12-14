use async_trait::async_trait;
use serde::Serialize;
use sqlx::{FromRow, Sqlite, SqlitePool, Transaction};

use wall_e_core::events::{EventDisposition, InboundEvent, SyncCursor};
use wall_e_core::ids::{AccountId, ChatId, RemoteId, TaskId, TaskRunId};
use wall_e_core::models::{Account, AccountState, AuditEvent, Chat, OutboxItem, UnifiedMessage};
use wall_e_core::policy::{ChatPolicy, TargetScope};
use wall_e_core::ports::{
    AccountRepository, AuditRepository, ChatRepository, EventRepository, MessageRepository,
    OutboxRepository, PolicyRepository,
};
use wall_e_core::scheduler::{
    ScheduledTask, ScheduledTaskState, TaskClaim, TaskRepository, TaskRunRecord, TaskRunState,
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

/// Media bytes cached for one message. The bytes are untrusted remote
/// content; callers must not forward them to AI, automation or outbound paths.
/// A conversation task row (ADR-0034). The task itself is kept as JSON owned
/// by the desktop shell; storage only binds it to its chat and account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMission {
    pub id: String,
    pub account_id: AccountId,
    pub chat_id: ChatId,
    pub status: String,
    pub data_json: String,
    pub updated_at_ms: i64,
}

/// One check-in round (ADR-0037). `data_json` is owned by the desktop shell;
/// storage binds the row to its task and account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCheckInRound {
    pub id: String,
    pub task_id: TaskId,
    pub account_id: AccountId,
    pub status: String,
    pub data_json: String,
    pub started_at_ms: i64,
    pub updated_at_ms: i64,
}

/// One audit row with the title of its chat, if it names one that still
/// exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAuditEvent {
    pub id: String,
    pub action: String,
    pub decision: String,
    pub reason: Option<String>,
    pub created_at: String,
    pub chat_title: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct CachedMessageMedia {
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

impl std::fmt::Debug for CachedMessageMedia {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CachedMessageMedia")
            .field("mime_type", &self.mime_type)
            .field("byte_len", &self.bytes.len())
            .finish()
    }
}

impl SqliteRepositories {
    /// Audit rows whose action starts with `action_prefix`, newest first, at
    /// most `limit`.
    pub async fn list_audit_events(
        &self,
        action_prefix: &str,
        limit: u32,
    ) -> PortResult<Vec<StoredAuditEvent>> {
        let rows =
            sqlx::query_as::<_, (String, String, String, Option<String>, String, Option<String>)>(
                "SELECT audit_events.id, audit_events.action, audit_events.decision,
                    audit_events.reason, audit_events.created_at, chats.title
             FROM audit_events
             LEFT JOIN chats
               ON chats.account_id = audit_events.account_id
              AND chats.id = audit_events.chat_id
             WHERE substr(audit_events.action, 1, length(?1)) = ?1
             ORDER BY audit_events.created_at DESC, audit_events.id DESC
             LIMIT ?2",
            )
            .bind(action_prefix)
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await
            .map_err(Self::map_db_error)?;
        Ok(rows
            .into_iter()
            .map(|(id, action, decision, reason, created_at, chat_title)| StoredAuditEvent {
                id,
                action,
                decision,
                reason,
                created_at,
                chat_title,
            })
            .collect())
    }

    /// Removes audit rows whose action starts with `action_prefix` and that
    /// are older than `before` (RFC 3339 UTC, compared as text); returns how
    /// many were removed.
    pub async fn prune_audit_events(&self, action_prefix: &str, before: &str) -> PortResult<u64> {
        let result = sqlx::query(
            "DELETE FROM audit_events
             WHERE substr(action, 1, length(?1)) = ?1 AND created_at < ?2",
        )
        .bind(action_prefix)
        .bind(before)
        .execute(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        Ok(result.rows_affected())
    }

    /// Returns cached media for a message and marks it as recently used.
    pub async fn load_message_media(
        &self,
        account_id: &AccountId,
        chat_id: &ChatId,
        remote_message_id: &RemoteId,
        now_ms: i64,
    ) -> PortResult<Option<CachedMessageMedia>> {
        let row = sqlx::query_as::<_, (String, Vec<u8>)>(
            "SELECT mime_type, data FROM message_media
             WHERE account_id = ? AND chat_id = ? AND remote_message_id = ?",
        )
        .bind(account_id.as_str())
        .bind(chat_id.as_str())
        .bind(remote_message_id.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        let Some((mime_type, bytes)) = row else {
            return Ok(None);
        };
        sqlx::query(
            "UPDATE message_media SET last_access_ms = ?
             WHERE account_id = ? AND chat_id = ? AND remote_message_id = ?",
        )
        .bind(now_ms)
        .bind(account_id.as_str())
        .bind(chat_id.as_str())
        .bind(remote_message_id.as_str())
        .execute(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        Ok(Some(CachedMessageMedia { mime_type, bytes }))
    }

    /// Stores media for a message, then evicts least-recently-used entries
    /// until the whole cache fits in `total_cap_bytes`. The new entry is kept
    /// unless it alone exceeds the cap, in which case nothing is stored.
    pub async fn store_message_media(
        &self,
        account_id: &AccountId,
        chat_id: &ChatId,
        remote_message_id: &RemoteId,
        media: &CachedMessageMedia,
        now_ms: i64,
        total_cap_bytes: u64,
    ) -> PortResult<()> {
        let byte_len = i64::try_from(media.bytes.len()).map_err(|_| PortError::Internal)?;
        let cap = i64::try_from(total_cap_bytes).unwrap_or(i64::MAX);
        if byte_len > cap {
            return Ok(());
        }
        let mut transaction = self.pool.begin().await.map_err(Self::map_db_error)?;
        Self::ensure_chat_account(&mut transaction, chat_id, account_id).await?;
        sqlx::query(
            "INSERT INTO message_media (
                account_id, chat_id, remote_message_id, mime_type, byte_len, data,
                created_at_ms, last_access_ms
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (chat_id, remote_message_id) DO UPDATE SET
                mime_type = excluded.mime_type,
                byte_len = excluded.byte_len,
                data = excluded.data,
                last_access_ms = excluded.last_access_ms",
        )
        .bind(account_id.as_str())
        .bind(chat_id.as_str())
        .bind(remote_message_id.as_str())
        .bind(&media.mime_type)
        .bind(byte_len)
        .bind(&media.bytes)
        .bind(now_ms)
        .bind(now_ms)
        .execute(&mut *transaction)
        .await
        .map_err(Self::map_db_error)?;
        loop {
            let total = sqlx::query_scalar::<_, i64>(
                "SELECT COALESCE(SUM(byte_len), 0) FROM message_media",
            )
            .fetch_one(&mut *transaction)
            .await
            .map_err(Self::map_db_error)?;
            if total <= cap {
                break;
            }
            let evicted = sqlx::query(
                "DELETE FROM message_media WHERE rowid = (
                    SELECT rowid FROM message_media
                    WHERE NOT (chat_id = ? AND remote_message_id = ?)
                    ORDER BY last_access_ms ASC, rowid ASC LIMIT 1
                 )",
            )
            .bind(chat_id.as_str())
            .bind(remote_message_id.as_str())
            .execute(&mut *transaction)
            .await
            .map_err(Self::map_db_error)?;
            if evicted.rows_affected() == 0 {
                break;
            }
        }
        transaction.commit().await.map_err(Self::map_db_error)
    }

    /// Returns the cached profile photo of a chat if it is still the photo
    /// identified by `photo_unique_id`.
    pub async fn load_chat_photo(
        &self,
        account_id: &AccountId,
        chat_id: &ChatId,
        photo_unique_id: &str,
    ) -> PortResult<Option<CachedMessageMedia>> {
        let row = sqlx::query_as::<_, (String, Vec<u8>)>(
            "SELECT mime_type, data FROM chat_photos
             WHERE account_id = ? AND chat_id = ? AND photo_unique_id = ?",
        )
        .bind(account_id.as_str())
        .bind(chat_id.as_str())
        .bind(photo_unique_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        Ok(row.map(|(mime_type, bytes)| CachedMessageMedia { mime_type, bytes }))
    }

    /// Stores (or replaces) the profile photo of a chat.
    pub async fn store_chat_photo(
        &self,
        account_id: &AccountId,
        chat_id: &ChatId,
        photo_unique_id: &str,
        media: &CachedMessageMedia,
        now_ms: i64,
    ) -> PortResult<()> {
        let mut transaction = self.pool.begin().await.map_err(Self::map_db_error)?;
        Self::ensure_chat_account(&mut transaction, chat_id, account_id).await?;
        sqlx::query(
            "INSERT INTO chat_photos (
                account_id, chat_id, photo_unique_id, mime_type, data, updated_at_ms
             ) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (chat_id) DO UPDATE SET
                photo_unique_id = excluded.photo_unique_id,
                mime_type = excluded.mime_type,
                data = excluded.data,
                updated_at_ms = excluded.updated_at_ms",
        )
        .bind(account_id.as_str())
        .bind(chat_id.as_str())
        .bind(photo_unique_id)
        .bind(&media.mime_type)
        .bind(&media.bytes)
        .bind(now_ms)
        .execute(&mut *transaction)
        .await
        .map_err(Self::map_db_error)?;
        transaction.commit().await.map_err(Self::map_db_error)
    }

    /// Stores (inserts or replaces) one conversation task (ADR-0034). The
    /// chat must belong to the account.
    pub async fn store_telegram_mission(&self, mission: &StoredMission) -> PortResult<()> {
        let mut transaction = self.pool.begin().await.map_err(Self::map_db_error)?;
        Self::ensure_chat_account(&mut transaction, &mission.chat_id, &mission.account_id).await?;
        sqlx::query(
            "INSERT INTO telegram_missions (
                id, account_id, chat_id, status, data_json, updated_at_ms
             ) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET
                status = excluded.status,
                data_json = excluded.data_json,
                updated_at_ms = excluded.updated_at_ms
             WHERE telegram_missions.account_id = excluded.account_id
               AND telegram_missions.chat_id = excluded.chat_id",
        )
        .bind(&mission.id)
        .bind(mission.account_id.as_str())
        .bind(mission.chat_id.as_str())
        .bind(&mission.status)
        .bind(&mission.data_json)
        .bind(mission.updated_at_ms)
        .execute(&mut *transaction)
        .await
        .map_err(Self::map_db_error)?;
        transaction.commit().await.map_err(Self::map_db_error)
    }

    /// All stored conversation tasks, newest first, at most `limit`.
    pub async fn list_telegram_missions(&self, limit: u32) -> PortResult<Vec<StoredMission>> {
        let rows = sqlx::query_as::<_, (String, String, String, String, String, i64)>(
            "SELECT id, account_id, chat_id, status, data_json, updated_at_ms
             FROM telegram_missions ORDER BY updated_at_ms DESC, id DESC LIMIT ?",
        )
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        rows.into_iter()
            .map(|(id, account_id, chat_id, status, data_json, updated_at_ms)| {
                Ok(StoredMission {
                    id,
                    account_id: AccountId::new(account_id).map_err(PortError::from)?,
                    chat_id: ChatId::new(chat_id).map_err(PortError::from)?,
                    status,
                    data_json,
                    updated_at_ms,
                })
            })
            .collect()
    }

    /// Removes one conversation task; removing a missing one is not an error.
    pub async fn delete_telegram_mission(&self, id: &str) -> PortResult<()> {
        sqlx::query("DELETE FROM telegram_missions WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(Self::map_db_error)?;
        Ok(())
    }

    /// Stores (inserts or updates) one check-in round (ADR-0037). A round
    /// never moves to another task or account.
    pub async fn store_check_in_round(&self, round: &StoredCheckInRound) -> PortResult<()> {
        let result = sqlx::query(
            "INSERT INTO telegram_check_in_rounds (
                id, task_id, account_id, status, data_json, started_at_ms, updated_at_ms
             ) VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET
                status = excluded.status,
                data_json = excluded.data_json,
                updated_at_ms = excluded.updated_at_ms
             WHERE telegram_check_in_rounds.task_id = excluded.task_id
               AND telegram_check_in_rounds.account_id = excluded.account_id",
        )
        .bind(&round.id)
        .bind(round.task_id.as_str())
        .bind(round.account_id.as_str())
        .bind(&round.status)
        .bind(&round.data_json)
        .bind(round.started_at_ms)
        .bind(round.updated_at_ms)
        .execute(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        if result.rows_affected() == 0 {
            return Err(PortError::Conflict);
        }
        Ok(())
    }

    /// Check-in rounds, newest first, at most `limit`.
    pub async fn list_check_in_rounds(&self, limit: u32) -> PortResult<Vec<StoredCheckInRound>> {
        let rows = sqlx::query_as::<_, (String, String, String, String, String, i64, i64)>(
            "SELECT id, task_id, account_id, status, data_json, started_at_ms, updated_at_ms
             FROM telegram_check_in_rounds
             ORDER BY started_at_ms DESC, id DESC LIMIT ?",
        )
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        rows.into_iter()
            .map(|(id, task_id, account_id, status, data_json, started_at_ms, updated_at_ms)| {
                Ok(StoredCheckInRound {
                    id,
                    task_id: TaskId::new(task_id).map_err(PortError::from)?,
                    account_id: AccountId::new(account_id).map_err(PortError::from)?,
                    status,
                    data_json,
                    started_at_ms,
                    updated_at_ms,
                })
            })
            .collect()
    }

    /// Creates several tasks together (ADR-0038): every task is inserted
    /// disabled and then enabled inside one transaction, so either all of
    /// them exist afterwards or none does. Each task keeps the state it asks
    /// for (enabled or disabled).
    pub async fn create_tasks_together(&self, tasks: &[ScheduledTask]) -> PortResult<()> {
        for task in tasks {
            task.validate()?;
        }
        let mut transaction = self.pool.begin().await.map_err(Self::map_db_error)?;
        for task in tasks {
            sqlx::query(
                "INSERT INTO scheduled_tasks
                 (id, name, schedule_json, action_json, state, timezone, next_due_at, revision, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(task.id.as_str())
            .bind(&task.name)
            .bind(serde_json::to_string(&task.schedule).map_err(|_| PortError::Internal)?)
            .bind(serde_json::to_string(&task.action).map_err(|_| PortError::Internal)?)
            .bind(format_enum(ScheduledTaskState::Disabled))
            .bind(task.timezone.as_str())
            .bind(task.next_due_at.as_ref().map(|value| value.as_str().to_owned()))
            .bind(i64::try_from(task.revision).map_err(|_| PortError::Internal)?)
            .bind(task.created_at.as_str())
            .bind(task.updated_at.as_str())
            .execute(&mut *transaction)
            .await
            .map_err(|error| if is_constraint(&error) { PortError::Conflict } else { Self::map_db_error(error) })?;
        }
        for task in tasks.iter().filter(|task| task.state == ScheduledTaskState::Enabled) {
            sqlx::query("UPDATE scheduled_tasks SET state = ? WHERE id = ?")
                .bind(format_enum(ScheduledTaskState::Enabled))
                .bind(task.id.as_str())
                .execute(&mut *transaction)
                .await
                .map_err(Self::map_db_error)?;
        }
        transaction.commit().await.map_err(Self::map_db_error)?;
        Ok(())
    }

    /// Deletes one check-in round; `false` when it did not exist.
    pub async fn delete_check_in_round(&self, id: &str) -> PortResult<bool> {
        let result = sqlx::query("DELETE FROM telegram_check_in_rounds WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(Self::map_db_error)?;
        Ok(result.rows_affected() > 0)
    }

    /// Deletes rounds that started before `before_ms` (the 30-day limit).
    pub async fn delete_check_in_rounds_before(&self, before_ms: i64) -> PortResult<u64> {
        let result = sqlx::query("DELETE FROM telegram_check_in_rounds WHERE started_at_ms < ?")
            .bind(before_ms)
            .execute(&self.pool)
            .await
            .map_err(Self::map_db_error)?;
        Ok(result.rows_affected())
    }

    /// The owner's note about the person in a chat (ADR-0030), if any.
    pub async fn load_chat_ai_note(
        &self,
        account_id: &AccountId,
        chat_id: &ChatId,
    ) -> PortResult<Option<String>> {
        sqlx::query_scalar::<_, String>(
            "SELECT note FROM chat_ai_notes WHERE account_id = ? AND chat_id = ?",
        )
        .bind(account_id.as_str())
        .bind(chat_id.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(Self::map_db_error)
    }

    /// Stores (or replaces) the note of a chat; an empty note removes it.
    /// Fails when the chat does not belong to the account.
    pub async fn store_chat_ai_note(
        &self,
        account_id: &AccountId,
        chat_id: &ChatId,
        note: &str,
        now_ms: i64,
    ) -> PortResult<()> {
        let mut transaction = self.pool.begin().await.map_err(Self::map_db_error)?;
        Self::ensure_chat_account(&mut transaction, chat_id, account_id).await?;
        if note.is_empty() {
            sqlx::query("DELETE FROM chat_ai_notes WHERE account_id = ? AND chat_id = ?")
                .bind(account_id.as_str())
                .bind(chat_id.as_str())
                .execute(&mut *transaction)
                .await
                .map_err(Self::map_db_error)?;
        } else {
            sqlx::query(
                "INSERT INTO chat_ai_notes (account_id, chat_id, note, updated_at_ms)
                 VALUES (?, ?, ?, ?)
                 ON CONFLICT (chat_id) DO UPDATE SET
                    note = excluded.note,
                    updated_at_ms = excluded.updated_at_ms",
            )
            .bind(account_id.as_str())
            .bind(chat_id.as_str())
            .bind(note)
            .bind(now_ms)
            .execute(&mut *transaction)
            .await
            .map_err(Self::map_db_error)?;
        }
        transaction.commit().await.map_err(Self::map_db_error)
    }

    /// Total bytes currently held by the media cache.
    pub async fn message_media_cache_bytes(&self) -> PortResult<u64> {
        let total =
            sqlx::query_scalar::<_, i64>("SELECT COALESCE(SUM(byte_len), 0) FROM message_media")
                .fetch_one(&self.pool)
                .await
                .map_err(Self::map_db_error)?;
        u64::try_from(total).map_err(|_| PortError::Internal)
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

    async fn list_accounts(
        &self,
        platform: wall_e_core::models::Platform,
    ) -> PortResult<Vec<Account>> {
        let rows = sqlx::query_as::<_, AccountRow>(
            "SELECT id, platform, account_kind, remote_id, credential_ref, state,
                    capabilities_json, created_at
             FROM accounts WHERE platform = ? ORDER BY created_at, id",
        )
        .bind(format_enum(platform))
        .fetch_all(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn update_account_state(
        &self,
        account_id: &AccountId,
        state: AccountState,
    ) -> PortResult<()> {
        let result = sqlx::query("UPDATE accounts SET state = ? WHERE id = ?")
            .bind(format_enum(state))
            .bind(account_id.as_str())
            .execute(&self.pool)
            .await
            .map_err(Self::map_db_error)?;
        if result.rows_affected() == 0 {
            return Err(PortError::NotFound);
        }
        Ok(())
    }

    async fn delete_account(&self, account_id: &AccountId) -> PortResult<()> {
        let result = sqlx::query("DELETE FROM accounts WHERE id = ?")
            .bind(account_id.as_str())
            .execute(&self.pool)
            .await
            .map_err(Self::map_db_error)?;
        if result.rows_affected() == 0 {
            return Err(PortError::NotFound);
        }
        Ok(())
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

    async fn list_chats(&self, account_id: &AccountId) -> PortResult<Vec<Chat>> {
        let rows = sqlx::query_as::<_, ChatRow>(
            "SELECT id, account_id, remote_chat_id, title, kind, updated_at
             FROM chats WHERE account_id = ? ORDER BY updated_at DESC, id",
        )
        .bind(account_id.as_str())
        .fetch_all(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        rows.into_iter().map(TryInto::try_into).collect()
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
        if let Some(message) = message
            && message.account_id != event.account_id
        {
            return Err(PortError::Conflict);
        }
        if let Some(cursor) = cursor
            && cursor.account_id != event.account_id
        {
            return Err(PortError::Conflict);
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

#[async_trait]
impl TaskRepository for SqliteRepositories {
    async fn create_task(&self, task: &ScheduledTask) -> PortResult<()> {
        task.validate()?;
        sqlx::query(
            "INSERT INTO scheduled_tasks
             (id, name, schedule_json, action_json, state, timezone, next_due_at, revision, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(task.id.as_str())
        .bind(&task.name)
        .bind(serde_json::to_string(&task.schedule).map_err(|_| PortError::Internal)?)
        .bind(serde_json::to_string(&task.action).map_err(|_| PortError::Internal)?)
        .bind(format_enum(task.state))
        .bind(task.timezone.as_str())
        .bind(task.next_due_at.as_ref().map(|value| value.as_str().to_owned()))
        .bind(i64::try_from(task.revision).map_err(|_| PortError::Internal)?)
        .bind(task.created_at.as_str())
        .bind(task.updated_at.as_str())
        .execute(&self.pool)
        .await
        .map_err(|error| if is_constraint(&error) { PortError::Conflict } else { Self::map_db_error(error) })?;
        Ok(())
    }

    async fn update_task(&self, task: &ScheduledTask, expected_revision: u64) -> PortResult<()> {
        task.validate()?;
        let next_revision = expected_revision.checked_add(1).ok_or(PortError::Internal)?;
        let result = sqlx::query(
            "UPDATE scheduled_tasks SET name = ?, schedule_json = ?, action_json = ?, state = ?,
             timezone = ?, next_due_at = ?, revision = ?, updated_at = ?
             WHERE id = ? AND revision = ?",
        )
        .bind(&task.name)
        .bind(serde_json::to_string(&task.schedule).map_err(|_| PortError::Internal)?)
        .bind(serde_json::to_string(&task.action).map_err(|_| PortError::Internal)?)
        .bind(format_enum(task.state))
        .bind(task.timezone.as_str())
        .bind(task.next_due_at.as_ref().map(|value| value.as_str().to_owned()))
        .bind(i64::try_from(next_revision).map_err(|_| PortError::Internal)?)
        .bind(task.updated_at.as_str())
        .bind(task.id.as_str())
        .bind(i64::try_from(expected_revision).map_err(|_| PortError::Internal)?)
        .execute(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        if result.rows_affected() == 0 {
            return Err(PortError::Conflict);
        }
        Ok(())
    }

    async fn delete_task(&self, task_id: &TaskId) -> PortResult<()> {
        let result = sqlx::query("DELETE FROM scheduled_tasks WHERE id = ?")
            .bind(task_id.as_str())
            .execute(&self.pool)
            .await
            .map_err(Self::map_db_error)?;
        if result.rows_affected() == 0 {
            return Err(PortError::NotFound);
        }
        Ok(())
    }

    async fn set_task_state(
        &self,
        task_id: &TaskId,
        state: ScheduledTaskState,
        updated_at: &UtcTimestamp,
    ) -> PortResult<()> {
        let result = sqlx::query("UPDATE scheduled_tasks SET state = ?, updated_at = ?, revision = revision + 1 WHERE id = ?")
            .bind(format_enum(state)).bind(updated_at.as_str()).bind(task_id.as_str())
            .execute(&self.pool).await.map_err(Self::map_db_error)?;
        if result.rows_affected() == 0 {
            return Err(PortError::NotFound);
        }
        Ok(())
    }

    async fn list_tasks(&self) -> PortResult<Vec<ScheduledTask>> {
        let rows = sqlx::query_as::<_, ScheduledTaskRow>(
            "SELECT id, name, schedule_json, action_json, state, timezone, next_due_at, revision, created_at, updated_at
             FROM scheduled_tasks ORDER BY next_due_at IS NULL, next_due_at, id",
        ).fetch_all(&self.pool).await.map_err(Self::map_db_error)?;
        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn list_task_runs(&self, task_id: &TaskId) -> PortResult<Vec<TaskRunRecord>> {
        let rows = sqlx::query_as::<_, TaskRunRow>(
            "SELECT id, task_id, scheduled_at, started_at, completed_at, state, error
             FROM scheduled_task_runs WHERE task_id = ? ORDER BY scheduled_at DESC, id DESC",
        )
        .bind(task_id.as_str())
        .fetch_all(&self.pool)
        .await
        .map_err(Self::map_db_error)?;
        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn claim_due_task(
        &self,
        now: &UtcTimestamp,
        run_id: &TaskRunId,
        next_due_at: Option<&UtcTimestamp>,
        next_state: ScheduledTaskState,
    ) -> PortResult<Option<TaskClaim>> {
        let mut transaction = self.pool.begin().await.map_err(Self::map_db_error)?;
        let row = sqlx::query_as::<_, ScheduledTaskRow>(
            "SELECT id, name, schedule_json, action_json, state, timezone, next_due_at, revision, created_at, updated_at
             FROM scheduled_tasks
             WHERE state = 'enabled' AND next_due_at IS NOT NULL AND next_due_at <= ?
             ORDER BY next_due_at, id LIMIT 1",
        ).bind(now.as_str()).fetch_optional(&mut *transaction).await.map_err(Self::map_db_error)?;
        let Some(row) = row else {
            transaction.commit().await.map_err(Self::map_db_error)?;
            return Ok(None);
        };
        let task: ScheduledTask = row.try_into()?;
        let scheduled_at = task.next_due_at.clone().ok_or(PortError::Internal)?;
        let inserted = sqlx::query(
            "INSERT INTO scheduled_task_runs (id, task_id, scheduled_at, started_at, state)
             VALUES (?, ?, ?, ?, 'running') ON CONFLICT(task_id, scheduled_at) DO NOTHING",
        )
        .bind(run_id.as_str())
        .bind(task.id.as_str())
        .bind(scheduled_at.as_str())
        .bind(now.as_str())
        .execute(&mut *transaction)
        .await
        .map_err(Self::map_db_error)?;
        if inserted.rows_affected() == 0 {
            transaction.rollback().await.map_err(Self::map_db_error)?;
            return Ok(None);
        }
        let updated = sqlx::query(
            "UPDATE scheduled_tasks SET next_due_at = ?, state = ?, revision = revision + 1, updated_at = ?
             WHERE id = ? AND revision = ?",
        ).bind(next_due_at.map(|value| value.as_str().to_owned())).bind(format_enum(next_state)).bind(now.as_str())
        .bind(task.id.as_str()).bind(i64::try_from(task.revision).map_err(|_| PortError::Internal)?)
        .execute(&mut *transaction).await.map_err(Self::map_db_error)?;
        if updated.rows_affected() != 1 {
            transaction.rollback().await.map_err(Self::map_db_error)?;
            return Err(PortError::Conflict);
        }
        transaction.commit().await.map_err(Self::map_db_error)?;
        Ok(Some(TaskClaim { task, run_id: run_id.clone(), scheduled_at }))
    }

    async fn claim_task_now(
        &self,
        task_id: &TaskId,
        now: &UtcTimestamp,
        run_id: &TaskRunId,
        next_due_at: Option<&UtcTimestamp>,
        next_state: ScheduledTaskState,
    ) -> PortResult<Option<TaskClaim>> {
        let mut transaction = self.pool.begin().await.map_err(Self::map_db_error)?;
        let row = sqlx::query_as::<_, ScheduledTaskRow>(
            "SELECT id, name, schedule_json, action_json, state, timezone, next_due_at, revision, created_at, updated_at
             FROM scheduled_tasks WHERE id = ? AND state = 'enabled' LIMIT 1",
        ).bind(task_id.as_str()).fetch_optional(&mut *transaction).await.map_err(Self::map_db_error)?;
        let Some(row) = row else {
            transaction.commit().await.map_err(Self::map_db_error)?;
            return Ok(None);
        };
        let task: ScheduledTask = row.try_into()?;
        let inserted = sqlx::query(
            "INSERT INTO scheduled_task_runs (id, task_id, scheduled_at, started_at, state)
             VALUES (?, ?, ?, ?, 'running') ON CONFLICT(task_id, scheduled_at) DO NOTHING",
        )
        .bind(run_id.as_str())
        .bind(task.id.as_str())
        .bind(now.as_str())
        .bind(now.as_str())
        .execute(&mut *transaction)
        .await
        .map_err(Self::map_db_error)?;
        if inserted.rows_affected() == 0 {
            transaction.rollback().await.map_err(Self::map_db_error)?;
            return Ok(None);
        }
        let updated = sqlx::query(
            "UPDATE scheduled_tasks SET next_due_at = ?, state = ?, revision = revision + 1, updated_at = ?
             WHERE id = ? AND revision = ?",
        )
        .bind(next_due_at.map(|value| value.as_str().to_owned()))
        .bind(format_enum(next_state))
        .bind(now.as_str())
        .bind(task.id.as_str())
        .bind(i64::try_from(task.revision).map_err(|_| PortError::Internal)?)
        .execute(&mut *transaction)
        .await
        .map_err(Self::map_db_error)?;
        if updated.rows_affected() != 1 {
            transaction.rollback().await.map_err(Self::map_db_error)?;
            return Err(PortError::Conflict);
        }
        transaction.commit().await.map_err(Self::map_db_error)?;
        Ok(Some(TaskClaim { task, run_id: run_id.clone(), scheduled_at: now.clone() }))
    }

    async fn complete_task_run(
        &self,
        run_id: &TaskRunId,
        state: TaskRunState,
        completed_at: &UtcTimestamp,
        error: Option<&str>,
    ) -> PortResult<()> {
        let result = sqlx::query("UPDATE scheduled_task_runs SET state = ?, completed_at = ?, error = ? WHERE id = ? AND state = 'running'")
            .bind(format_enum(state)).bind(completed_at.as_str()).bind(error).bind(run_id.as_str())
            .execute(&self.pool).await.map_err(Self::map_db_error)?;
        if result.rows_affected() == 0 {
            return Err(PortError::Conflict);
        }
        Ok(())
    }

    async fn recover_running_task_runs(&self, recovered_at: &UtcTimestamp) -> PortResult<u64> {
        let result = sqlx::query("UPDATE scheduled_task_runs SET state = 'interrupted', completed_at = ?, error = 'application_restart' WHERE state = 'running'")
            .bind(recovered_at.as_str()).execute(&self.pool).await.map_err(Self::map_db_error)?;
        Ok(result.rows_affected())
    }
}

#[derive(Debug, FromRow)]
struct ScheduledTaskRow {
    id: String,
    name: String,
    schedule_json: String,
    action_json: String,
    state: String,
    timezone: String,
    next_due_at: Option<String>,
    revision: i64,
    created_at: String,
    updated_at: String,
}

impl TryFrom<ScheduledTaskRow> for ScheduledTask {
    type Error = PortError;
    fn try_from(row: ScheduledTaskRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id.parse()?,
            name: row.name,
            schedule: serde_json::from_str(&row.schedule_json).map_err(|_| PortError::Internal)?,
            action: serde_json::from_str(&row.action_json).map_err(|_| PortError::Internal)?,
            state: parse_enum(&row.state)?,
            timezone: wall_e_core::TimeZoneId::new(row.timezone).map_err(PortError::Domain)?,
            next_due_at: row
                .next_due_at
                .as_deref()
                .map(UtcTimestamp::parse)
                .transpose()
                .map_err(PortError::Domain)?,
            revision: u64::try_from(row.revision).map_err(|_| PortError::Internal)?,
            created_at: UtcTimestamp::parse(&row.created_at).map_err(PortError::Domain)?,
            updated_at: UtcTimestamp::parse(&row.updated_at).map_err(PortError::Domain)?,
        })
    }
}

#[derive(Debug, FromRow)]
struct TaskRunRow {
    id: String,
    task_id: String,
    scheduled_at: String,
    started_at: String,
    completed_at: Option<String>,
    state: String,
    error: Option<String>,
}

impl TryFrom<TaskRunRow> for TaskRunRecord {
    type Error = PortError;
    fn try_from(row: TaskRunRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id.parse()?,
            task_id: row.task_id.parse()?,
            scheduled_at: UtcTimestamp::parse(&row.scheduled_at).map_err(PortError::Domain)?,
            started_at: UtcTimestamp::parse(&row.started_at).map_err(PortError::Domain)?,
            completed_at: row
                .completed_at
                .as_deref()
                .map(UtcTimestamp::parse)
                .transpose()
                .map_err(PortError::Domain)?,
            state: parse_enum(&row.state)?,
            error: row.error,
        })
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

fn format_enum<T: Serialize>(value: T) -> String {
    serde_json::to_value(value)
        .expect("serializing a persisted enum cannot fail")
        .as_str()
        .expect("persisted enums must serialize as strings")
        .to_owned()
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

#[cfg(test)]
mod legacy_enum_spelling_tests {
    //! Rows written before `format_enum` switched from lowercased `Debug`
    //! output to serde `snake_case` store multi-word variants without an
    //! underscore. They must still load through the normal read path.

    use wall_e_core::models::{
        Account, AccountKind, AccountState, Capabilities, Chat, ChatKind, Platform,
    };
    use wall_e_core::policy::{AutomationMode, ChatPolicy, TargetScope};
    use wall_e_core::ports::{AccountRepository, ChatRepository, PolicyRepository};
    use wall_e_core::value_objects::{DisplayName, UtcTimestamp};
    use wall_e_core::{AccountId, ChatId, IdentityId, RemoteId};

    use crate::SqliteStore;

    fn timestamp() -> UtcTimestamp {
        UtcTimestamp::parse("2026-12-06T00:00:00Z").expect("synthetic timestamp is valid")
    }

    fn account() -> Account {
        Account {
            id: AccountId::new("legacy-account").unwrap(),
            platform: Platform::Mock,
            account_kind: AccountKind::Bot,
            remote_id: RemoteId::new("remote-legacy-account").unwrap(),
            credential_ref: None,
            state: AccountState::Connected,
            capabilities: Capabilities::default(),
            created_at: timestamp(),
        }
    }

    fn target() -> TargetScope {
        TargetScope {
            account_id: AccountId::new("legacy-account").unwrap(),
            chat_id: ChatId::new("legacy-chat").unwrap(),
            recipient_id: IdentityId::new("legacy-recipient").unwrap(),
        }
    }

    #[tokio::test]
    async fn legacy_authrequired_account_state_still_loads() {
        let store = SqliteStore::connect_in_memory().await.unwrap();
        let repositories = store.repositories();
        repositories.insert_account(&account()).await.unwrap();
        sqlx::query("UPDATE accounts SET state = 'authrequired' WHERE id = 'legacy-account'")
            .execute(&repositories.pool)
            .await
            .unwrap();

        let loaded = repositories
            .load_account(&AccountId::new("legacy-account").unwrap())
            .await
            .unwrap()
            .expect("legacy account row is readable");
        assert_eq!(loaded.state, AccountState::AuthRequired);
    }

    #[tokio::test]
    async fn legacy_boundedauto_policy_mode_still_loads() {
        let store = SqliteStore::connect_in_memory().await.unwrap();
        let repositories = store.repositories();
        repositories.insert_account(&account()).await.unwrap();
        repositories
            .insert_chat(&Chat {
                id: ChatId::new("legacy-chat").unwrap(),
                account_id: AccountId::new("legacy-account").unwrap(),
                remote_chat_id: RemoteId::new("remote-legacy-chat").unwrap(),
                title: DisplayName::new("Synthetic legacy chat").unwrap(),
                kind: ChatKind::Direct,
                updated_at: timestamp(),
            })
            .await
            .unwrap();
        repositories
            .upsert_policy(&ChatPolicy::default_denied(target(), timestamp()))
            .await
            .unwrap();
        sqlx::query(
            "UPDATE chat_policies SET mode = 'boundedauto' WHERE account_id = 'legacy-account'",
        )
        .execute(&repositories.pool)
        .await
        .unwrap();

        let loaded = repositories
            .load_policy(&target())
            .await
            .unwrap()
            .expect("legacy policy row is readable");
        assert_eq!(loaded.mode, AutomationMode::BoundedAuto);
    }
}

#[cfg(test)]
mod audit_list_tests {
    use wall_e_core::AuditEventId;
    use wall_e_core::models::AuditEvent;
    use wall_e_core::ports::AuditRepository;
    use wall_e_core::value_objects::UtcTimestamp;

    use crate::SqliteStore;

    fn event(id: &str, action: &str, at: &str) -> AuditEvent {
        AuditEvent {
            id: AuditEventId::new(id).unwrap(),
            account_id: None,
            chat_id: None,
            action: action.to_owned(),
            decision: "done".to_owned(),
            reason: Some("risk=people".to_owned()),
            created_at: UtcTimestamp::parse(at).unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_newest_first_by_prefix_and_prunes_old_rows() {
        let store = SqliteStore::connect_in_memory().await.unwrap();
        let repositories = store.repositories();
        repositories.append(&event("a1", "assistant.send", "2026-11-01T10:00:00Z")).await.unwrap();
        repositories.append(&event("a2", "assistant.auto", "2026-12-10T10:00:00Z")).await.unwrap();
        repositories.append(&event("o1", "policy.check", "2026-12-11T10:00:00Z")).await.unwrap();

        let listed = repositories.list_audit_events("assistant.", 10).await.unwrap();
        let ids: Vec<&str> = listed.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(ids, ["a2", "a1"]);
        assert_eq!(listed[0].chat_title, None);

        let removed =
            repositories.prune_audit_events("assistant.", "2026-11-14T00:00:00Z").await.unwrap();
        assert_eq!(removed, 1);
        let listed = repositories.list_audit_events("assistant.", 10).await.unwrap();
        assert_eq!(listed.len(), 1);
        // Other audit rows are never touched by the assistant's pruning.
        assert_eq!(repositories.list_audit_events("policy.", 10).await.unwrap().len(), 1);
    }
}
