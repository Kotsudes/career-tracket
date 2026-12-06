use super::Database;
use career_application::{
    Appearance, CatalogRepository, Category, Company, PreferencesRepository, RepositoryError,
};
use career_application::{WorkspaceRepository, WorkspaceSummary};
use career_domain::{UtcInstant, ValidationError};
use sqlx::Row;

pub(super) fn field<'r, T>(
    row: &'r sqlx::sqlite::SqliteRow,
    column: &str,
) -> Result<T, RepositoryError>
where
    T: sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>,
{
    row.try_get(column).map_err(failure)
}

impl WorkspaceRepository for Database {
    async fn summary(&self) -> Result<WorkspaceSummary, RepositoryError> {
        let row=sqlx::query("SELECT (SELECT count(*) FROM applications WHERE archived_at IS NULL) AS applications, (SELECT count(*) FROM contacts WHERE archived_at IS NULL) AS contacts, (SELECT count(*) FROM interviews) AS interviews, (SELECT count(*) FROM reminders WHERE status='pending') AS reminders, (SELECT count(*) FROM resumes WHERE archived_at IS NULL) AS resumes, (SELECT count(*) FROM email_templates) AS templates")
            .fetch_one(&self.pool).await.map_err(failure)?;
        let mut summary = WorkspaceSummary::default();
        summary.applications = field(&row, "applications")?;
        summary.contacts = field(&row, "contacts")?;
        summary.interviews = field(&row, "interviews")?;
        summary.reminders = field(&row, "reminders")?;
        summary.resumes = field(&row, "resumes")?;
        summary.templates = field(&row, "templates")?;
        Ok(summary)
    }
}

pub(super) fn failure(error: sqlx::Error) -> RepositoryError {
    if let Some(db) = error.as_database_error() {
        if db.is_unique_violation() {
            return RepositoryError::Conflict;
        }
        // SQLite's ON DELETE RESTRICT uses SQLITE_CONSTRAINT_TRIGGER (1811),
        // which SQLx 0.8.6 does not classify as a foreign-key violation.
        // Match the FK message as well: other trigger failures remain distinct.
        let restrict_reference =
            db.code().as_deref() == Some("1811") && db.message() == "FOREIGN KEY constraint failed";
        if db.is_foreign_key_violation() || restrict_reference {
            return RepositoryError::Reference;
        }
        if db.is_check_violation() {
            return RepositoryError::Constraint;
        }
    }
    RepositoryError::Unavailable(Box::new(error))
}
pub(super) fn parse<T: std::str::FromStr<Err = ValidationError>>(
    value: String,
) -> Result<T, RepositoryError> {
    value.parse().map_err(RepositoryError::InvalidData)
}

impl CatalogRepository for Database {
    async fn categories(&self) -> Result<Vec<Category>, RepositoryError> {
        sqlx::query(
            "SELECT * FROM categories WHERE archived_at IS NULL ORDER BY normalized_name,id",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(failure)?
        .into_iter()
        .map(super::catalog::read_category)
        .collect()
    }
    async fn companies(&self) -> Result<Vec<Company>, RepositoryError> {
        sqlx::query("SELECT * FROM companies WHERE archived_at IS NULL ORDER BY normalized_name,id")
            .fetch_all(&self.pool)
            .await
            .map_err(failure)?
            .into_iter()
            .map(super::catalog::read_company)
            .collect()
    }
    async fn insert_company(&self, company: &Company) -> Result<(), RepositoryError> {
        sqlx::query("INSERT INTO companies(id,name,normalized_name,created_at,updated_at,website,careers_url,sector,country,notes) VALUES(?,?,?,?,?,?,?,?,?,?)")
            .bind(company.id.to_string()).bind(company.name.as_str()).bind(company.name.normalized())
            .bind(company.created_at.to_string()).bind(company.updated_at.to_string())
            .bind(&company.website).bind(&company.careers_url).bind(&company.sector).bind(&company.country).bind(&company.notes)
            .execute(&self.pool).await.map_err(failure)?;
        Ok(())
    }
}

impl PreferencesRepository for Database {
    async fn appearance(&self) -> Result<Appearance, RepositoryError> {
        let json: Option<String> =
            sqlx::query_scalar("SELECT value_json FROM settings WHERE key='appearance.theme'")
                .fetch_optional(&self.pool)
                .await
                .map_err(failure)?;
        let invalid = || {
            RepositoryError::InvalidData(ValidationError::new(
                "appearance.theme",
                "Préférence de thème invalide ou absente",
            ))
        };
        let value: serde_json::Value =
            serde_json::from_str(&json.ok_or_else(invalid)?).map_err(|_| invalid())?;
        match value.as_str() {
            Some("system") => Ok(Appearance::System),
            Some("light") => Ok(Appearance::Light),
            Some("dark") => Ok(Appearance::Dark),
            _ => Err(invalid()),
        }
    }
    async fn set_appearance(
        &self,
        value: Appearance,
        at: UtcInstant,
    ) -> Result<(), RepositoryError> {
        let json = serde_json::Value::String(value.as_str().into()).to_string();
        let result = sqlx::query(
            "UPDATE settings SET value_json=?,updated_at=? WHERE key='appearance.theme'",
        )
        .bind(json)
        .bind(at.to_string())
        .execute(&self.pool)
        .await
        .map_err(failure)?;
        if result.rows_affected() != 1 {
            return Err(RepositoryError::InvalidData(ValidationError::new(
                "appearance.theme",
                "Préférence absente",
            )));
        }
        Ok(())
    }
}
