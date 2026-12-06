use super::{
    Database,
    repository::{failure, field, parse},
};
use career_application::{
    ApplicationAdministration, ApplicationPage, ApplicationQuery, ApplicationRepository,
    ApplicationRow, EventEntry, RepositoryError, StatusHistoryEntry, select_applications,
};
use career_domain::{
    Application, ApplicationDraft, ApplicationFields, EntityId, UtcInstant, normalize_name,
};
use sqlx::{QueryBuilder, Sqlite, sqlite::SqliteRow};

const COLUMNS: &str = "company_id,category_id,title,status,applied_date,offer_url,description,resume_version_id,country,city,start_date,contract_type,source,salary_min,salary_max,currency,remote_type,interest,notes,updated_at";

fn write_query(application: &Application, insert: bool) -> QueryBuilder<'static, Sqlite> {
    let mut query = if insert {
        QueryBuilder::new(format!(
            "INSERT INTO applications(id,created_at,{COLUMNS}) VALUES("
        ))
    } else {
        QueryBuilder::new(format!("UPDATE applications SET ({COLUMNS})=("))
    };
    let draft = application.draft();
    let fields = draft.fields();
    {
        let mut values = query.separated(",");
        if insert {
            values
                .push_bind(application.id().to_string())
                .push_bind(application.created_at().to_string());
        }
        values
            .push_bind(draft.company_id().to_string())
            .push_bind(draft.category_id().to_string())
            .push_bind(draft.title().as_str().to_owned())
            .push_bind(draft.status().as_str())
            .push_bind(draft.applied_date().map(|value| value.to_string()))
            .push_bind(fields.offer_url.clone())
            .push_bind(fields.description.clone())
            .push_bind(fields.resume_version_id.map(|value| value.to_string()))
            .push_bind(fields.country.clone())
            .push_bind(fields.city.clone())
            .push_bind(fields.start_date.map(|value| value.to_string()))
            .push_bind(fields.contract_type.as_str())
            .push_bind(fields.source.clone())
            .push_bind(fields.salary_min)
            .push_bind(fields.salary_max)
            .push_bind(fields.currency.clone())
            .push_bind(fields.remote_type.map(|value| value.as_str()))
            .push_bind(fields.interest.map(i64::from))
            .push_bind(fields.notes.clone())
            .push_bind(application.updated_at().to_string());
    }
    query.push(")");
    if !insert {
        query
            .push(" WHERE id=")
            .push_bind(application.id().to_string());
    }
    query
}
fn read_application(row: &SqliteRow) -> Result<Application, RepositoryError> {
    let fields = ApplicationFields {
        offer_url: field(row, "offer_url")?,
        description: field(row, "description")?,
        resume_version_id: field::<Option<String>>(row, "resume_version_id")?
            .map(parse)
            .transpose()?,
        country: field(row, "country")?,
        city: field(row, "city")?,
        start_date: field::<Option<String>>(row, "start_date")?
            .map(parse)
            .transpose()?,
        contract_type: parse(field(row, "contract_type")?)?,
        source: field(row, "source")?,
        salary_min: field(row, "salary_min")?,
        salary_max: field(row, "salary_max")?,
        currency: field(row, "currency")?,
        remote_type: field::<Option<String>>(row, "remote_type")?
            .map(parse)
            .transpose()?,
        interest: field(row, "interest")?,
        notes: field(row, "notes")?,
    };
    let draft = ApplicationDraft::new(
        parse(field(row, "company_id")?)?,
        parse(field(row, "category_id")?)?,
        field::<&str>(row, "title")?,
    )
    .and_then(|draft| draft.with_fields(fields))
    .map_err(RepositoryError::InvalidData)?
    .with_status(
        parse(field(row, "status")?)?,
        field::<Option<String>>(row, "applied_date")?
            .map(parse)
            .transpose()?,
    )
    .map_err(RepositoryError::InvalidData)?;
    Application::new(
        parse(field(row, "id")?)?,
        draft,
        parse(field(row, "created_at")?)?,
        parse(field(row, "updated_at")?)?,
    )
    .map_err(RepositoryError::InvalidData)
}
fn read_row(row: SqliteRow) -> Result<ApplicationRow, RepositoryError> {
    Ok(ApplicationRow {
        application: read_application(&row)?,
        company_name: field(&row, "company_name")?,
        category_name: field(&row, "category_name")?,
        archived: field::<i64>(&row, "archived")? != 0,
    })
}
const JOIN: &str = "SELECT a.*,c.name AS company_name,k.name AS category_name,(a.archived_at IS NOT NULL) AS archived FROM applications a JOIN companies c ON c.id=a.company_id JOIN categories k ON k.id=a.category_id";
fn url_key(value: &str) -> &str {
    value
        .split('#')
        .next()
        .unwrap_or(value)
        .trim_end_matches('/')
}

impl ApplicationRepository for Database {
    async fn insert_application(&self, application: &Application) -> Result<(), RepositoryError> {
        let mut transaction = self.pool.begin().await.map_err(failure)?;
        write_query(application, true)
            .build()
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        sqlx::query("INSERT INTO application_status_history(id,application_id,old_status,new_status,changed_at) VALUES(?,?,NULL,?,?)")
            .bind(EntityId::generate().to_string()).bind(application.id().to_string()).bind(application.draft().status().as_str())
            .bind(application.created_at().to_string()).execute(&mut *transaction).await.map_err(failure)?;
        super::reminders::recalculate_reminders_tx(
            &mut transaction,
            application.id(),
            application.updated_at(),
        )
        .await?;
        transaction.commit().await.map_err(failure)
    }
    async fn application(&self, id: EntityId) -> Result<Option<Application>, RepositoryError> {
        sqlx::query("SELECT * FROM applications WHERE id=?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(failure)?
            .as_ref()
            .map(read_application)
            .transpose()
    }
}
impl ApplicationAdministration for Database {
    async fn update_application(
        &self,
        before: &Application,
        after: &Application,
    ) -> Result<(), RepositoryError> {
        if before.id() != after.id()
            || before.created_at() != after.created_at()
            || after.updated_at() < before.updated_at()
        {
            return Err(RepositoryError::Constraint);
        }
        // Reserve the writer before reading, so the history corresponds to the committed snapshot.
        let mut transaction = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(failure)?;
        let actual = sqlx::query("SELECT * FROM applications WHERE id=?")
            .bind(before.id().to_string())
            .fetch_optional(&mut *transaction)
            .await
            .map_err(failure)?
            .ok_or(RepositoryError::NotFound)?;
        if read_application(&actual)? != *before {
            return Err(RepositoryError::Conflict);
        }
        write_query(after, false)
            .build()
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        if before.draft().status() != after.draft().status() {
            sqlx::query("INSERT INTO application_status_history(id,application_id,old_status,new_status,changed_at) VALUES(?,?,?,?,?)")
                .bind(EntityId::generate().to_string()).bind(after.id().to_string()).bind(before.draft().status().as_str())
                .bind(after.draft().status().as_str()).bind(after.updated_at().to_string())
                .execute(&mut *transaction).await.map_err(failure)?;
        }
        super::reminders::recalculate_reminders_tx(
            &mut transaction,
            after.id(),
            after.updated_at(),
        )
        .await?;
        transaction.commit().await.map_err(failure)
    }
    async fn delete_application(&self, id: EntityId) -> Result<(), RepositoryError> {
        let mut transaction = self.pool.begin().await.map_err(failure)?;
        let result = sqlx::query("DELETE FROM applications WHERE id=?")
            .bind(id.to_string())
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        if result.rows_affected() != 1 {
            return Err(RepositoryError::NotFound);
        }
        transaction.commit().await.map_err(failure)
    }
    async fn application_page(
        &self,
        query: &ApplicationQuery,
        offset: u32,
    ) -> Result<ApplicationPage, RepositoryError> {
        // Personal local base: fetch the rows once, then filter/sort/paginate in Rust
        // so Unicode normalization stays consistent with duplicate detection.
        let rows = sqlx::query(&format!("{JOIN} ORDER BY a.created_at DESC,a.id"))
            .fetch_all(&self.pool)
            .await
            .map_err(failure)?
            .into_iter()
            .map(read_row)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(select_applications(rows, query, offset))
    }
    async fn application_row(
        &self,
        id: EntityId,
    ) -> Result<Option<ApplicationRow>, RepositoryError> {
        sqlx::query(&format!("{JOIN} WHERE a.id=?"))
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(failure)?
            .map(read_row)
            .transpose()
    }
    async fn application_history(
        &self,
        id: EntityId,
    ) -> Result<Vec<StatusHistoryEntry>, RepositoryError> {
        sqlx::query(
            "SELECT old_status,new_status,changed_at FROM application_status_history WHERE application_id=? ORDER BY changed_at,rowid",
        )
        .bind(id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(failure)?
        .into_iter()
        .map(|row| {
            Ok(StatusHistoryEntry {
                changed_at: parse(field(&row, "changed_at")?)?,
                old_status: field::<Option<String>>(&row, "old_status")?
                    .map(|value| value.parse())
                    .transpose()
                    .map_err(RepositoryError::InvalidData)?,
                new_status: parse(field(&row, "new_status")?)?,
            })
        })
        .collect()
    }
    async fn set_application_archived(
        &self,
        id: EntityId,
        archived: bool,
        at: UtcInstant,
    ) -> Result<(), RepositoryError> {
        let result = sqlx::query("UPDATE applications SET archived_at=? WHERE id=?")
            .bind(if archived { Some(at.to_string()) } else { None })
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(failure)?;
        if result.rows_affected() != 1 {
            return Err(RepositoryError::NotFound);
        }
        Ok(())
    }
    async fn application_duplicates(
        &self,
        draft: &ApplicationDraft,
        except: Option<EntityId>,
    ) -> Result<Vec<ApplicationRow>, RepositoryError> {
        // Local personal catalog: compare canonical URLs and Unicode names in Rust, without relying on SQLite's ASCII lower().
        let candidates=sqlx::query(&format!("{JOIN} WHERE (a.company_id=? OR a.offer_url IS NOT NULL) ORDER BY a.created_at DESC,a.id"))
            .bind(draft.company_id().to_string()).fetch_all(&self.pool).await.map_err(failure)?;
        let title = draft.title().normalized();
        candidates
            .into_iter()
            .map(read_row)
            .filter_map(|row| match row {
                Ok(row) if Some(row.application.id()) == except => None,
                Ok(row) => {
                    let other = row.application.draft();
                    let same_title = other.company_id() == draft.company_id()
                        && normalize_name(other.title().as_str()) == title;
                    let same_url = match (&other.fields().offer_url, &draft.fields().offer_url) {
                        (Some(a), Some(b)) => url_key(a) == url_key(b),
                        _ => false,
                    };
                    (same_title || same_url).then_some(Ok(row))
                }
                Err(error) => Some(Err(error)),
            })
            .take(10)
            .collect()
    }
    async fn recent_events(&self, limit: u32) -> Result<Vec<EventEntry>, RepositoryError> {
        sqlx::query(
            "SELECT e.id,e.application_id,e.type,e.occurred_at,e.notes,a.title AS application_title,c.name AS company_name FROM application_events e JOIN applications a ON a.id=e.application_id LEFT JOIN companies c ON c.id=a.company_id ORDER BY e.occurred_at DESC,e.rowid DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(failure)?
        .into_iter()
        .map(|row| {
            Ok(EventEntry {
                id: parse(field(&row, "id")?)?,
                application_id: parse(field(&row, "application_id")?)?,
                kind: field(&row, "type")?,
                occurred_at: parse(field(&row, "occurred_at")?)?,
                notes: field(&row, "notes")?,
                application_title: field(&row, "application_title")?,
                company_name: field(&row, "company_name")?,
            })
        })
        .collect()
    }
    async fn last_interaction(
        &self,
        application_id: EntityId,
    ) -> Result<Option<UtcInstant>, RepositoryError> {
        let row = sqlx::query(
            "SELECT MAX(occurred_at) AS last_at FROM application_events WHERE application_id=?",
        )
        .bind(application_id.to_string())
        .fetch_one(&self.pool)
        .await
        .map_err(failure)?;
        field::<Option<String>>(&row, "last_at")?
            .map(|value| value.parse())
            .transpose()
            .map_err(RepositoryError::InvalidData)
    }
}
