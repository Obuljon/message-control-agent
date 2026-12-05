use std::path::Path;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{SqlitePool, migrate::MigrateError};
use thiserror::Error;

mod repositories;

pub use repositories::SqliteRepositories;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("SQLite connection failed")]
    Connection(#[source] sqlx::Error),

    #[error("SQLite migration failed")]
    Migration(#[source] MigrateError),
}

#[derive(Clone)]
pub struct SqliteStore {
    pool: SqlitePool,
}

impl SqliteStore {
    pub async fn connect(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path = path.as_ref();
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5))
            .journal_mode(SqliteJournalMode::Wal);
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await
            .map_err(StorageError::Connection)?;
        Self::from_pool(pool).await
    }

    pub async fn connect_in_memory() -> Result<Self, StorageError> {
        let options = SqliteConnectOptions::new()
            .filename(":memory:")
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(StorageError::Connection)?;
        Self::from_pool(pool).await
    }

    async fn from_pool(pool: SqlitePool) -> Result<Self, StorageError> {
        sqlx::migrate!("./migrations").run(&pool).await.map_err(StorageError::Migration)?;
        Ok(Self { pool })
    }

    pub fn repositories(&self) -> SqliteRepositories {
        SqliteRepositories::new(self.pool.clone())
    }

    pub async fn inbound_event_count(&self) -> Result<i64, wall_e_core::PortError> {
        sqlx::query_scalar("SELECT COUNT(*) FROM inbound_events")
            .fetch_one(&self.pool)
            .await
            .map_err(|_| wall_e_core::PortError::Internal)
    }

    pub async fn message_count(&self) -> Result<i64, wall_e_core::PortError> {
        sqlx::query_scalar("SELECT COUNT(*) FROM messages")
            .fetch_one(&self.pool)
            .await
            .map_err(|_| wall_e_core::PortError::Internal)
    }
}
