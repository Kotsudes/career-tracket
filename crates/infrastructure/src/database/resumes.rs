//! Resume persistence: resumes, versions and the RESTRICT usage counter.
use super::{
    Database,
    repository::{failure, field, parse},
};
use career_application::{RepositoryError, ResumeRepository, ResumeRow, VersionChoiceRow};
use career_domain::{EntityId, Resume, ResumeDraft, ResumeVersion, UtcInstant};
use sqlx::sqlite::SqliteRow;

fn read_resume(row: &SqliteRow) -> Result<Resume, RepositoryError> {
    Resume::new(
        parse(field(row, "id")?)?,
        ResumeDraft {
            name: field(row, "name")?,
            category_id: field::<Option<String>>(row, "category_id")?
                .map(|value| value.parse())
                .transpose()
                .map_err(RepositoryError::InvalidData)?,
            language: field(row, "language")?,
        },
        field::<Option<String>>(row, "archived_at")?
            .map(|value| value.parse())
            .transpose()
            .map_err(RepositoryError::InvalidData)?,
        parse(field(row, "created_at")?)?,
        parse(field(row, "updated_at")?)?,
    )
    .map_err(RepositoryError::InvalidData)
}

fn read_version(row: &SqliteRow) -> Result<ResumeVersion, RepositoryError> {
    ResumeVersion::new(
        parse(field(row, "id")?)?,
        parse(field(row, "resume_id")?)?,
        field::<i64>(row, "version_number")?
            .try_into()
            .map_err(|_| {
                RepositoryError::InvalidData(career_domain::ValidationError::new(
                    "version_number",
                    "numéro invalide",
                ))
            })?,
        field(row, "relative_path")?,
        field(row, "original_name")?,
        field(row, "sha256")?,
        field::<i64>(row, "size_bytes")?.try_into().map_err(|_| {
            RepositoryError::InvalidData(career_domain::ValidationError::new(
                "size_bytes",
                "taille invalide",
            ))
        })?,
        parse(field(row, "created_at")?)?,
    )
    .map_err(RepositoryError::InvalidData)
}

impl ResumeRepository for Database {
    async fn insert_resume(&self, resume: &Resume) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO resumes(id,name,category_id,language,archived_at,created_at,updated_at) VALUES(?,?,?,?,?,?,?)",
        )
        .bind(resume.id().to_string())
        .bind(resume.name())
        .bind(resume.category_id().map(|id| id.to_string()))
        .bind(resume.language())
        .bind(resume.archived_at().map(|at| at.to_string()))
        .bind(resume.created_at().to_string())
        .bind(resume.updated_at().to_string())
        .execute(&self.pool)
        .await
        .map_err(failure)?;
        Ok(())
    }
    async fn update_resume(&self, before: &Resume, after: &Resume) -> Result<(), RepositoryError> {
        if before.id() != after.id() || before.created_at() != after.created_at() {
            return Err(RepositoryError::Constraint);
        }
        let mut transaction = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(failure)?;
        let actual = sqlx::query("SELECT * FROM resumes WHERE id=?")
            .bind(before.id().to_string())
            .fetch_optional(&mut *transaction)
            .await
            .map_err(failure)?
            .ok_or(RepositoryError::NotFound)?;
        if read_resume(&actual)? != *before {
            return Err(RepositoryError::Conflict);
        }
        sqlx::query(
            "UPDATE resumes SET name=?,category_id=?,language=?,archived_at=?,updated_at=? WHERE id=?",
        )
        .bind(after.name())
        .bind(after.category_id().map(|id| id.to_string()))
        .bind(after.language())
        .bind(after.archived_at().map(|at| at.to_string()))
        .bind(after.updated_at().to_string())
        .bind(after.id().to_string())
        .execute(&mut *transaction)
        .await
        .map_err(failure)?;
        transaction.commit().await.map_err(failure)
    }
    async fn list_resumes(&self) -> Result<Vec<ResumeRow>, RepositoryError> {
        sqlx::query(
            "SELECT r.*,(SELECT COUNT(*) FROM resume_versions v WHERE v.resume_id=r.id) AS version_count FROM resumes r ORDER BY r.name COLLATE NOCASE,r.id",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(failure)?
        .into_iter()
        .map(|row| {
            Ok(ResumeRow {
                resume: read_resume(&row)?,
                version_count: field::<i64>(&row, "version_count")?
                    .try_into()
                    .map_err(|_| RepositoryError::InvalidData(career_domain::ValidationError::new("version_count", "compteur invalide")))?,
            })
        })
        .collect()
    }
    async fn resume_versions(
        &self,
        resume_id: EntityId,
    ) -> Result<Vec<ResumeVersion>, RepositoryError> {
        sqlx::query("SELECT * FROM resume_versions WHERE resume_id=? ORDER BY version_number DESC,rowid DESC")
            .bind(resume_id.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(failure)?
            .into_iter()
            .map(|row| read_version(&row))
            .collect()
    }
    async fn version(
        &self,
        version_id: EntityId,
    ) -> Result<Option<ResumeVersion>, RepositoryError> {
        sqlx::query("SELECT * FROM resume_versions WHERE id=?")
            .bind(version_id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(failure)?
            .map(|row| read_version(&row))
            .transpose()
    }
    async fn insert_version(&self, version: &ResumeVersion) -> Result<(), RepositoryError> {
        let mut transaction = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(failure)?;
        // FK RESTRICT on resume_id rejects an unknown resume; make it a clean NotFound.
        let resume = sqlx::query("SELECT id FROM resumes WHERE id=?")
            .bind(version.resume_id().to_string())
            .fetch_optional(&mut *transaction)
            .await
            .map_err(failure)?;
        if resume.is_none() {
            return Err(RepositoryError::NotFound);
        }
        sqlx::query(
            "INSERT INTO resume_versions(id,resume_id,version_number,relative_path,original_name,sha256,size_bytes,created_at) VALUES(?,?,?,?,?,?,?,?)",
        )
        .bind(version.id().to_string())
        .bind(version.resume_id().to_string())
        .bind(i64::from(version.version_number()))
        .bind(version.relative_path())
        .bind(version.original_name())
        .bind(version.sha256())
        .bind(version.size_bytes() as i64)
        .bind(version.created_at().to_string())
        .execute(&mut *transaction)
        .await
        .map_err(failure)?;
        transaction.commit().await.map_err(failure)
    }
    async fn version_usages(&self, version_id: EntityId) -> Result<u32, RepositoryError> {
        let row =
            sqlx::query("SELECT COUNT(*) AS uses FROM applications WHERE resume_version_id=?")
                .bind(version_id.to_string())
                .fetch_one(&self.pool)
                .await
                .map_err(failure)?;
        Ok(field::<i64>(&row, "uses")?.try_into().map_err(|_| {
            RepositoryError::InvalidData(career_domain::ValidationError::new(
                "uses",
                "compteur invalide",
            ))
        })?)
    }
    async fn delete_version(&self, version_id: EntityId) -> Result<(), RepositoryError> {
        let result = sqlx::query("DELETE FROM resume_versions WHERE id=?")
            .bind(version_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(failure)?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::NotFound);
        }
        Ok(())
    }
    async fn list_version_choices(&self) -> Result<Vec<VersionChoiceRow>, RepositoryError> {
        sqlx::query(
            "SELECT v.id AS version_id,v.resume_id,r.name AS resume_name,v.version_number,v.original_name FROM resume_versions v JOIN resumes r ON r.id=v.resume_id WHERE r.archived_at IS NULL ORDER BY r.name COLLATE NOCASE,v.version_number DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(failure)?
        .into_iter()
        .map(|row| {
            Ok(VersionChoiceRow {
                version_id: parse(field(&row, "version_id")?)?,
                resume_id: parse(field(&row, "resume_id")?)?,
                resume_name: field(&row, "resume_name")?,
                version_number: field::<i64>(&row, "version_number")?.try_into().map_err(|_| {
                    RepositoryError::InvalidData(career_domain::ValidationError::new(
                        "version_number",
                        "numéro invalide",
                    ))
                })?,
                original_name: field(&row, "original_name")?,
            })
        })
        .collect()
    }
    async fn default_for_category(
        &self,
        category_id: EntityId,
    ) -> Result<Option<EntityId>, RepositoryError> {
        let row = sqlx::query("SELECT resume_id FROM category_default_resumes WHERE category_id=?")
            .bind(category_id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(failure)?;
        match row {
            None => Ok(None),
            Some(row) => Ok(Some(parse(field::<String>(&row, "resume_id")?)?)),
        }
    }
    async fn set_default_for_category(
        &self,
        category_id: EntityId,
        resume_id: EntityId,
    ) -> Result<(), RepositoryError> {
        let now = UtcInstant::from_millis(chrono::Utc::now().timestamp_millis())
            .map_err(RepositoryError::InvalidData)?;
        sqlx::query(
            "INSERT INTO category_default_resumes(category_id,resume_id,created_at,updated_at) VALUES(?,?,?,?) ON CONFLICT(category_id) DO UPDATE SET resume_id=excluded.resume_id,updated_at=excluded.updated_at",
        )
        .bind(category_id.to_string())
        .bind(resume_id.to_string())
        .bind(now.to_string())
        .bind(now.to_string())
        .execute(&self.pool)
        .await
        .map_err(failure)?;
        Ok(())
    }
}
