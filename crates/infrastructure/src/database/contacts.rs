use super::{
    Database,
    repository::{failure, field, parse},
};
use career_application::{
    ContactAdministration, ContactPage, ContactQuery, ContactRepository, ContactRow,
    RepositoryError, select_contacts,
};
use career_domain::{Contact, ContactDraft, EntityId, UtcInstant, normalize_name};
use sqlx::{QueryBuilder, Sqlite, sqlite::SqliteRow};

const COLUMNS: &str =
    "company_id,first_name,last_name,job_title,phone,email,linkedin_url,role,notes,updated_at";

fn write_query(contact: &Contact, insert: bool) -> QueryBuilder<'static, Sqlite> {
    let mut query = if insert {
        QueryBuilder::new(format!(
            "INSERT INTO contacts(id,created_at,{COLUMNS}) VALUES("
        ))
    } else {
        QueryBuilder::new(format!("UPDATE contacts SET ({COLUMNS})=("))
    };
    let draft = contact.draft();
    {
        let mut values = query.separated(",");
        if insert {
            values
                .push_bind(contact.id().to_string())
                .push_bind(contact.created_at().to_string());
        }
        values
            .push_bind(draft.company_id.map(|id| id.to_string()))
            .push_bind(draft.first_name.clone())
            .push_bind(draft.last_name.clone())
            .push_bind(draft.job_title.clone())
            .push_bind(draft.phone.clone())
            .push_bind(draft.email.clone())
            .push_bind(draft.linkedin_url.clone())
            .push_bind(draft.role.clone())
            .push_bind(draft.notes.clone())
            .push_bind(contact.updated_at().to_string());
    }
    query.push(")");
    if !insert {
        query.push(" WHERE id=").push_bind(contact.id().to_string());
    }
    query
}

fn read_contact(row: &SqliteRow) -> Result<Contact, RepositoryError> {
    Contact::new(
        parse(field(row, "id")?)?,
        ContactDraft {
            first_name: field(row, "first_name")?,
            last_name: field(row, "last_name")?,
            company_id: field::<Option<String>>(row, "company_id")?
                .map(parse)
                .transpose()?,
            job_title: field(row, "job_title")?,
            phone: field(row, "phone")?,
            email: field(row, "email")?,
            linkedin_url: field(row, "linkedin_url")?,
            role: field(row, "role")?,
            notes: field(row, "notes")?,
        },
        parse(field(row, "created_at")?)?,
        parse(field(row, "updated_at")?)?,
    )
    .map_err(RepositoryError::InvalidData)
}

const JOIN: &str = "SELECT c.*,co.name AS company_name,(c.archived_at IS NOT NULL) AS archived,(SELECT count(*) FROM application_contacts ac WHERE ac.contact_id=c.id) AS applications FROM contacts c LEFT JOIN companies co ON co.id=c.company_id";

fn read_row(row: SqliteRow) -> Result<ContactRow, RepositoryError> {
    Ok(ContactRow {
        contact: read_contact(&row)?,
        company_name: field(&row, "company_name")?,
        archived: field::<i64>(&row, "archived")? != 0,
        applications: field::<i64>(&row, "applications")?.max(0) as u32,
    })
}

impl ContactRepository for Database {
    async fn insert_contact(&self, contact: &Contact) -> Result<(), RepositoryError> {
        write_query(contact, true)
            .build()
            .execute(&self.pool)
            .await
            .map_err(failure)?;
        Ok(())
    }
    async fn contact(&self, id: EntityId) -> Result<Option<Contact>, RepositoryError> {
        sqlx::query("SELECT * FROM contacts WHERE id=?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(failure)?
            .as_ref()
            .map(read_contact)
            .transpose()
    }
}

impl ContactAdministration for Database {
    async fn update_contact(
        &self,
        before: &Contact,
        after: &Contact,
    ) -> Result<(), RepositoryError> {
        if before.id() != after.id()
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
        let actual = sqlx::query("SELECT * FROM contacts WHERE id=?")
            .bind(before.id().to_string())
            .fetch_optional(&mut *transaction)
            .await
            .map_err(failure)?
            .ok_or(RepositoryError::NotFound)?;
        if read_contact(&actual)? != *before {
            return Err(RepositoryError::Conflict);
        }
        write_query(after, false)
            .build()
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        transaction.commit().await.map_err(failure)
    }
    async fn delete_contact(&self, id: EntityId) -> Result<(), RepositoryError> {
        // Associations are detached by ON DELETE CASCADE; events keep their text with contact_id NULL.
        let result = sqlx::query("DELETE FROM contacts WHERE id=?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(failure)?;
        if result.rows_affected() != 1 {
            return Err(RepositoryError::NotFound);
        }
        Ok(())
    }
    async fn set_contact_archived(
        &self,
        id: EntityId,
        archived: bool,
        at: UtcInstant,
    ) -> Result<(), RepositoryError> {
        let result = sqlx::query("UPDATE contacts SET archived_at=? WHERE id=?")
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
    async fn contact_page(
        &self,
        query: &ContactQuery,
        offset: u32,
    ) -> Result<ContactPage, RepositoryError> {
        let rows = sqlx::query(&format!("{JOIN} ORDER BY c.created_at DESC,c.id"))
            .fetch_all(&self.pool)
            .await
            .map_err(failure)?
            .into_iter()
            .map(read_row)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(select_contacts(rows, query, offset))
    }
    async fn contact_duplicates(
        &self,
        draft: &ContactDraft,
        except: Option<EntityId>,
    ) -> Result<Vec<ContactRow>, RepositoryError> {
        let candidates = sqlx::query(&format!("{JOIN} ORDER BY c.created_at DESC,c.id"))
            .fetch_all(&self.pool)
            .await
            .map_err(failure)?
            .into_iter()
            .map(read_row)
            .collect::<Result<Vec<_>, _>>()?;
        let name = normalize_name(&draft.full_name());
        Ok(candidates
            .into_iter()
            .filter(|row| {
                Some(row.contact.id()) != except
                    && row.contact.draft().company_id == draft.company_id
                    && normalize_name(&row.contact.draft().full_name()) == name
            })
            .take(10)
            .collect())
    }
    async fn application_contacts(
        &self,
        application_id: EntityId,
    ) -> Result<Vec<ContactRow>, RepositoryError> {
        sqlx::query(&format!(
            "{JOIN} JOIN application_contacts ac ON ac.contact_id=c.id WHERE ac.application_id=? ORDER BY c.last_name,c.first_name,c.id"
        ))
        .bind(application_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(failure)?
        .into_iter()
        .map(read_row)
        .collect()
    }
    async fn associate_contact(
        &self,
        application_id: EntityId,
        contact_id: EntityId,
    ) -> Result<(), RepositoryError> {
        // Both sides must exist; the join table enforces the pair uniqueness.
        let mut transaction = self.pool.begin().await.map_err(failure)?;
        for (table, id) in [("applications", application_id), ("contacts", contact_id)] {
            let exists =
                sqlx::query_scalar::<_, i64>(&format!("SELECT count(*) FROM {table} WHERE id=?"))
                    .bind(id.to_string())
                    .fetch_one(&mut *transaction)
                    .await
                    .map_err(failure)?;
            if exists != 1 {
                return Err(RepositoryError::NotFound);
            }
        }
        sqlx::query(
            "INSERT OR IGNORE INTO application_contacts(application_id,contact_id) VALUES(?,?)",
        )
        .bind(application_id.to_string())
        .bind(contact_id.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(failure)?;
        transaction.commit().await.map_err(failure)
    }
    async fn dissociate_contact(
        &self,
        application_id: EntityId,
        contact_id: EntityId,
    ) -> Result<(), RepositoryError> {
        // Only the association row is removed; contact and application stay untouched.
        sqlx::query("DELETE FROM application_contacts WHERE application_id=? AND contact_id=?")
            .bind(application_id.to_string())
            .bind(contact_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(failure)?;
        Ok(())
    }
}
