use super::Database;
use career_application::{
    Appearance, ApplicationRepository, CatalogRepository, Category, Company, PreferencesRepository,
    RepositoryError,
};
use career_application::{WorkspaceRepository, WorkspaceSummary};
use career_domain::{Application, ApplicationDraft, EntityId, Name, UtcInstant, ValidationError};
use sqlx::Row;

fn field<'r, T>(row: &'r sqlx::sqlite::SqliteRow, column: &str) -> Result<T, RepositoryError>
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

fn failure(error: sqlx::Error) -> RepositoryError {
    if let Some(db) = error.as_database_error() {
        if db.is_unique_violation() {
            return RepositoryError::Conflict;
        }
        if db.is_foreign_key_violation() {
            return RepositoryError::Reference;
        }
        if db.is_check_violation() {
            return RepositoryError::Constraint;
        }
    }
    RepositoryError::Unavailable(Box::new(error))
}
fn parse<T: std::str::FromStr<Err = ValidationError>>(value: String) -> Result<T, RepositoryError> {
    value.parse().map_err(RepositoryError::InvalidData)
}

impl CatalogRepository for Database {
    async fn categories(&self) -> Result<Vec<Category>, RepositoryError> {
        sqlx::query("SELECT id,name,color FROM categories WHERE archived_at IS NULL ORDER BY normalized_name,id")
            .fetch_all(&self.pool).await.map_err(failure)?.into_iter().map(|row| Ok(Category::new(parse(field(&row,"id")?)?,field(&row,"name")?,field(&row,"color")?))).collect()
    }
    async fn companies(&self) -> Result<Vec<Company>, RepositoryError> {
        sqlx::query("SELECT id,name,created_at,updated_at FROM companies WHERE archived_at IS NULL ORDER BY normalized_name,id")
            .fetch_all(&self.pool).await.map_err(failure)?.into_iter().map(|row| {
                let mut company=Company::new(parse(field(&row,"id")?)?, Name::new(field::<&str>(&row,"name")?).map_err(RepositoryError::InvalidData)?,parse(field(&row,"created_at")?)?);
                company.updated_at=parse(field(&row,"updated_at")?)?;
                Ok(company)
            }).collect()
    }
    async fn insert_company(&self, company: &Company) -> Result<(), RepositoryError> {
        sqlx::query("INSERT INTO companies(id,name,normalized_name,created_at,updated_at) VALUES(?,?,?,?,?)")
            .bind(company.id.to_string()).bind(company.name.as_str()).bind(company.name.normalized())
            .bind(company.created_at.to_string()).bind(company.updated_at.to_string()).execute(&self.pool).await.map_err(failure)?;
        Ok(())
    }
}

impl ApplicationRepository for Database {
    async fn insert_application(&self, application: &Application) -> Result<(), RepositoryError> {
        let draft = application.draft();
        let mut transaction = self.pool.begin().await.map_err(failure)?;
        sqlx::query("INSERT INTO applications(id,company_id,category_id,title,status,applied_date,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?)")
            .bind(application.id().to_string()).bind(draft.company_id().to_string()).bind(draft.category_id().to_string())
            .bind(draft.title().as_str()).bind(draft.status().as_str()).bind(draft.applied_date().map(|date|date.to_string()))
            .bind(application.created_at().to_string()).bind(application.updated_at().to_string())
            .execute(&mut *transaction).await.map_err(failure)?;
        sqlx::query("INSERT INTO application_status_history(id,application_id,old_status,new_status,changed_at) VALUES(?,?,NULL,?,?)")
            .bind(EntityId::generate().to_string()).bind(application.id().to_string()).bind(draft.status().as_str()).bind(application.created_at().to_string())
            .execute(&mut *transaction).await.map_err(failure)?;
        transaction.commit().await.map_err(failure)?;
        Ok(())
    }
    async fn application(&self, id: EntityId) -> Result<Option<Application>, RepositoryError> {
        let Some(row)=sqlx::query("SELECT id,company_id,category_id,title,status,applied_date,created_at,updated_at FROM applications WHERE id=?")
            .bind(id.to_string()).fetch_optional(&self.pool).await.map_err(failure)? else {return Ok(None)};
        let draft = ApplicationDraft::new(
            parse(field(&row, "company_id")?)?,
            parse(field(&row, "category_id")?)?,
            field::<&str>(&row, "title")?,
        )
        .map_err(RepositoryError::InvalidData)?
        .with_status(
            parse(field(&row, "status")?)?,
            field::<Option<String>>(&row, "applied_date")?
                .map(parse)
                .transpose()?,
        )
        .map_err(RepositoryError::InvalidData)?;
        Ok(Some(
            Application::new(
                parse(field(&row, "id")?)?,
                draft,
                parse(field(&row, "created_at")?)?,
                parse(field(&row, "updated_at")?)?,
            )
            .map_err(RepositoryError::InvalidData)?,
        ))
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
