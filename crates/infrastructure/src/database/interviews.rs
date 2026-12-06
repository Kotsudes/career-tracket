use super::{
    Database,
    repository::{failure, field, parse},
};
use career_application::{
    InterviewAdministration, RepositoryError, UpcomingInterview, interview_event_note,
};
use career_domain::{EntityId, Interview, InterviewDraft};
use sqlx::{QueryBuilder, Sqlite, sqlite::SqliteRow};

const COLUMNS: &str = "application_id,title,type,starts_at,timezone,duration_minutes,location,meeting_url,status,result,notes,updated_at";

fn write_query(interview: &Interview, insert: bool) -> QueryBuilder<'static, Sqlite> {
    let mut query = if insert {
        QueryBuilder::new(format!(
            "INSERT INTO interviews(id,created_at,{COLUMNS}) VALUES("
        ))
    } else {
        QueryBuilder::new(format!("UPDATE interviews SET ({COLUMNS})=("))
    };
    let draft = interview.draft();
    {
        let mut values = query.separated(",");
        if insert {
            values
                .push_bind(interview.id().to_string())
                .push_bind(interview.created_at().to_string());
        }
        values
            .push_bind(interview.application_id().to_string())
            .push_bind(draft.title.clone())
            .push_bind(draft.kind.as_str())
            .push_bind(draft.starts_at.to_string())
            .push_bind(draft.timezone.clone())
            .push_bind(draft.duration_minutes.map(i64::from))
            .push_bind(draft.location.clone())
            .push_bind(draft.meeting_url.clone())
            .push_bind(interview.state().as_str())
            .push_bind(draft.result.clone())
            .push_bind(draft.notes.clone())
            .push_bind(interview.updated_at().to_string());
    }
    query.push(")");
    if !insert {
        query
            .push(" WHERE id=")
            .push_bind(interview.id().to_string());
    }
    query
}

fn read_interview(row: &SqliteRow) -> Result<Interview, RepositoryError> {
    Interview::new(
        parse(field(row, "id")?)?,
        parse(field(row, "application_id")?)?,
        InterviewDraft {
            title: field(row, "title")?,
            kind: parse(field(row, "type")?)?,
            starts_at: parse(field(row, "starts_at")?)?,
            timezone: field(row, "timezone")?,
            duration_minutes: field::<Option<i64>>(row, "duration_minutes")?
                .map(|value| u32::try_from(value))
                .transpose()
                .map_err(|_| {
                    RepositoryError::InvalidData(career_domain::ValidationError::new(
                        "duration_minutes",
                        "durée invalide",
                    ))
                })?,
            location: field(row, "location")?,
            meeting_url: field(row, "meeting_url")?,
            result: field(row, "result")?,
            notes: field(row, "notes")?,
        },
        parse(field(row, "status")?)?,
        parse(field(row, "created_at")?)?,
        parse(field(row, "updated_at")?)?,
    )
    .map_err(RepositoryError::InvalidData)
}

impl InterviewAdministration for Database {
    async fn insert_interview(&self, interview: &Interview) -> Result<(), RepositoryError> {
        let mut transaction = self.pool.begin().await.map_err(failure)?;
        write_query(interview, true)
            .build()
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        sqlx::query("INSERT INTO application_events(id,application_id,contact_id,type,occurred_at,notes,created_at,updated_at) VALUES(?,?,NULL,'interview',?,?,?,?)")
            .bind(EntityId::generate().to_string())
            .bind(interview.application_id().to_string())
            .bind(interview.created_at().to_string())
            .bind(interview_event_note(None, interview))
            .bind(interview.created_at().to_string())
            .bind(interview.created_at().to_string())
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        super::reminders::recalculate_reminders_tx(
            &mut transaction,
            interview.application_id(),
            interview.updated_at(),
        )
        .await?;
        transaction.commit().await.map_err(failure)
    }
    async fn update_interview(
        &self,
        before: &Interview,
        after: &Interview,
    ) -> Result<(), RepositoryError> {
        if before.id() != after.id()
            || before.application_id() != after.application_id()
            || before.created_at() != after.created_at()
            || after.updated_at() < before.updated_at()
        {
            return Err(RepositoryError::Constraint);
        }
        let mut transaction = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(failure)?;
        let actual = sqlx::query("SELECT * FROM interviews WHERE id=?")
            .bind(before.id().to_string())
            .fetch_optional(&mut *transaction)
            .await
            .map_err(failure)?
            .ok_or(RepositoryError::NotFound)?;
        if read_interview(&actual)? != *before {
            return Err(RepositoryError::Conflict);
        }
        write_query(after, false)
            .build()
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        if before.draft().starts_at != after.draft().starts_at || before.state() != after.state() {
            sqlx::query("INSERT INTO application_events(id,application_id,contact_id,type,occurred_at,notes,created_at,updated_at) VALUES(?,?,NULL,'interview',?,?,?,?)")
                .bind(EntityId::generate().to_string())
                .bind(after.application_id().to_string())
                .bind(after.updated_at().to_string())
                .bind(interview_event_note(Some(before), after))
                .bind(after.updated_at().to_string())
                .bind(after.updated_at().to_string())
                .execute(&mut *transaction)
                .await
                .map_err(failure)?;
        }
        super::reminders::recalculate_reminders_tx(
            &mut transaction,
            after.application_id(),
            after.updated_at(),
        )
        .await?;
        transaction.commit().await.map_err(failure)
    }
    async fn application_interviews(
        &self,
        application_id: EntityId,
    ) -> Result<Vec<Interview>, RepositoryError> {
        sqlx::query("SELECT * FROM interviews WHERE application_id=? ORDER BY starts_at,rowid")
            .bind(application_id.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(failure)?
            .into_iter()
            .map(|row| read_interview(&row))
            .collect()
    }
    async fn upcoming_interviews(&self) -> Result<Vec<UpcomingInterview>, RepositoryError> {
        sqlx::query(
            "SELECT i.*,a.title AS application_title,c.name AS company_name FROM interviews i JOIN applications a ON a.id=i.application_id LEFT JOIN companies c ON c.id=a.company_id WHERE i.status='planned' ORDER BY i.starts_at,i.rowid",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(failure)?
        .into_iter()
        .map(|row| {
            Ok(UpcomingInterview {
                interview: read_interview(&row)?,
                application_title: field(&row, "application_title")?,
                company_name: field(&row, "company_name")?,
            })
        })
        .collect()
    }
}
