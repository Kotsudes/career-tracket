use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use std::{path::Path, time::Duration};

#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Migration(#[from] sqlx::migrate::MigrateError),
}

/// File-backed POC store. The caller must supply an isolated data directory.
#[derive(Clone)]
pub struct ProbeStore {
    pool: SqlitePool,
}

impl ProbeStore {
    pub async fn open(path: &Path) -> Result<Self, ProbeError> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_millis(500));
        let pool = SqlitePoolOptions::new()
            .max_connections(2)
            .connect_with(options)
            .await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    pub async fn insert(&self, id: i64, value: &str) -> Result<(), ProbeError> {
        sqlx::query("INSERT INTO probe(id, value) VALUES(?, ?)")
            .bind(id)
            .bind(value)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn read(&self, id: i64) -> Result<Option<String>, ProbeError> {
        Ok(sqlx::query_scalar("SELECT value FROM probe WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?)
    }

    pub async fn update(&self, id: i64, value: &str) -> Result<(), ProbeError> {
        sqlx::query("UPDATE probe SET value = ? WHERE id = ?")
            .bind(value)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete(&self, id: i64) -> Result<(), ProbeError> {
        sqlx::query("DELETE FROM probe WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// One durable POC reminder; restarting never postpones or recreates it.
    pub async fn schedule_once(&self, due_at: i64) -> Result<(), ProbeError> {
        sqlx::query("INSERT OR IGNORE INTO poc_reminders(id, due_at) VALUES(1, ?)")
            .bind(due_at)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn reminder_due(&self, now: i64) -> Result<bool, ProbeError> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM poc_reminders WHERE delivered = 0 AND due_at <= ?",
        )
        .bind(now)
        .fetch_one(&self.pool)
        .await?
            > 0)
    }

    pub async fn mark_delivered(&self) -> Result<(), ProbeError> {
        sqlx::query("UPDATE poc_reminders SET delivered = 1 WHERE id = 1")
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }

    /// Delivery never removes the reminder from the POC's visible history.
    pub async fn reminder_status(&self) -> Result<Option<(i64, bool)>, ProbeError> {
        Ok(
            sqlx::query_as("SELECT due_at, delivered FROM poc_reminders WHERE id = 1")
                .fetch_optional(&self.pool)
                .await?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn crud_rollback_reopen_and_constraints() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::Builder::new()
            .prefix("career poc spaces ")
            .tempdir()?;
        let path = directory.path().join("probe.sqlite");
        let store = ProbeStore::open(&path).await?;
        store.insert(1, "persisted").await?;
        assert!(store.insert(1, "duplicate").await.is_err());
        assert!(store.insert(2, "").await.is_err());
        store.insert(2, "temporary").await?;
        store.update(2, "changed").await?;
        assert_eq!(store.read(2).await?.as_deref(), Some("changed"));
        store.delete(2).await?;
        assert_eq!(store.read(2).await?, None);
        let mut transaction = store.pool.begin().await?;
        sqlx::query("UPDATE probe SET value = 'rolled back' WHERE id = 1")
            .execute(&mut *transaction)
            .await?;
        transaction.rollback().await?;
        assert_eq!(store.read(1).await?.as_deref(), Some("persisted"));
        let mut locked = store.pool.begin().await?;
        sqlx::query("UPDATE probe SET value = 'locked' WHERE id = 1")
            .execute(&mut *locked)
            .await?;
        let started = std::time::Instant::now();
        assert!(store.update(1, "contender").await.is_err());
        assert!(started.elapsed() >= Duration::from_millis(400));
        locked.rollback().await?;
        // Hold both physical connections so their PRAGMAs are checked individually.
        let mut first = store.pool.acquire().await?;
        let mut second = store.pool.acquire().await?;
        for connection in [&mut first, &mut second] {
            assert_eq!(
                sqlx::query_scalar::<_, i64>("PRAGMA foreign_keys")
                    .fetch_one(&mut **connection)
                    .await?,
                1
            );
            assert_eq!(
                sqlx::query_scalar::<_, String>("PRAGMA journal_mode")
                    .fetch_one(&mut **connection)
                    .await?,
                "wal"
            );
            assert_eq!(
                sqlx::query_scalar::<_, i64>("PRAGMA busy_timeout")
                    .fetch_one(&mut **connection)
                    .await?,
                500
            );
            assert!(
                sqlx::query("INSERT INTO probe_child(id, probe_id) VALUES(1, 999)")
                    .execute(&mut **connection)
                    .await
                    .is_err()
            );
        }
        drop(first);
        drop(second);
        store.close().await;
        let reopened = ProbeStore::open(&path).await?;
        assert_eq!(reopened.read(1).await?.as_deref(), Some("persisted"));
        reopened.close().await;
        Ok(())
    }

    #[tokio::test]
    async fn durable_reminder_and_deduplication() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("probe.sqlite");
        let store = ProbeStore::open(&path).await?;
        store.schedule_once(100).await?;
        assert!(!store.reminder_due(99).await?);
        store.close().await;
        let store = ProbeStore::open(&path).await?;
        store.schedule_once(200).await?;
        assert!(store.reminder_due(100).await?);
        store.mark_delivered().await?;
        store.schedule_once(300).await?;
        assert!(!store.reminder_due(500).await?);
        assert_eq!(store.reminder_status().await?, Some((100, true)));
        store.close().await;
        Ok(())
    }

    #[tokio::test]
    async fn rejects_invalid_database_parent() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        assert!(
            ProbeStore::open(&directory.path().join("absent/probe.sqlite"))
                .await
                .is_err()
        );
        Ok(())
    }
}
