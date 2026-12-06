//! Product connection policy and append-only migrations, separate from phase 0.
mod applications;
mod catalog;
mod contacts;
mod interviews;
mod reminders;
mod repository;
mod resumes;
#[cfg(test)]
mod tests;
use crate::storage::{StorageError, StorageNamespace, StoragePaths};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use std::time::Duration;
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations/product");

#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("Ouverture de la base impossible")]
    Sql(#[from] sqlx::Error),
    #[error("Migration de la base impossible")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("Préparation du stockage interrompue")]
    Worker(#[from] tokio::task::JoinError),
}

#[derive(Clone)]
pub struct Database {
    pool: SqlitePool,
}
impl Database {
    pub async fn open(paths: &StoragePaths) -> Result<Self, DatabaseError> {
        if paths.namespace() != StorageNamespace::Product {
            return Err(StorageError::NamespaceConflict.into());
        }
        let owned = paths.clone();
        tokio::task::spawn_blocking(move || owned.initialize()).await??;
        let options = SqliteConnectOptions::new()
            .filename(paths.database())
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(2));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await?;
        if let Err(error) = MIGRATOR.run(&pool).await {
            pool.close().await;
            return Err(error.into());
        }
        Ok(Self { pool })
    }
    pub async fn close(&self) {
        self.pool.close().await;
    }
}
