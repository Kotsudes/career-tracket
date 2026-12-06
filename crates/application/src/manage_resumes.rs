//! Resume library use cases: CRUD resumes and atomic version import (file copy + row, with cleanup on failure).
use crate::{Clock, RepositoryError, ServiceError};
use career_domain::{
    EntityId, Resume, ResumeDraft, ResumeVersion, build_relative_path, is_valid_relative_path,
    resume_extension,
};
use std::{future::Future, path::Path};

/// Typed failure of a document import; the caller must not leave a partial file behind.
#[derive(Debug, thiserror::Error)]
pub enum DocumentError {
    #[error("Fichier introuvable : {0}")]
    NotFound(String),
    #[error("Extension non autorisée (pdf, docx, odt) : {0}")]
    Extension(String),
    #[error("Fichier trop volumineux (limite {limit} octets)")]
    TooLarge { limit: u64 },
    #[error("Chemin relatif dangereux refusé")]
    UnsafePath,
    #[error("Échec de copie du fichier : {0}")]
    Io(String),
}
/// File bytes moved into the versioned store; implemented by infrastructure.
pub trait DocumentStore: Send + Sync {
    fn import_atomic(
        &self,
        source: &Path,
        relative_path: &str,
        max_bytes: u64,
    ) -> impl Future<Output = Result<ImportReceipt, DocumentError>> + Send;
    fn remove(&self, relative_path: &str)
    -> impl Future<Output = Result<(), DocumentError>> + Send;
    /// Copies a stored version out to `dest_dir/original_name` without ever touching the stored file;
    /// refuses to overwrite an existing destination.
    fn copy_out(
        &self,
        relative_path: &str,
        original_name: &str,
        dest_dir: &Path,
    ) -> impl Future<Output = Result<std::path::PathBuf, DocumentError>> + Send;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportReceipt {
    pub sha256: String,
    pub size_bytes: u64,
}

/// One resume with its version count for the library list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumeRow {
    pub resume: Resume,
    pub version_count: u32,
}

/// Flat version entry for selectors: version id + display label context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionChoiceRow {
    pub version_id: EntityId,
    pub resume_id: EntityId,
    pub resume_name: String,
    pub version_number: u32,
    pub original_name: String,
}

pub trait ResumeRepository: Send + Sync {
    fn insert_resume(
        &self,
        resume: &Resume,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Atomic update; reject a stale snapshot.
    fn update_resume(
        &self,
        before: &Resume,
        after: &Resume,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn list_resumes(&self) -> impl Future<Output = Result<Vec<ResumeRow>, RepositoryError>> + Send;
    fn resume_versions(
        &self,
        resume_id: EntityId,
    ) -> impl Future<Output = Result<Vec<ResumeVersion>, RepositoryError>> + Send;
    fn version(
        &self,
        version_id: EntityId,
    ) -> impl Future<Output = Result<Option<ResumeVersion>, RepositoryError>> + Send;
    fn insert_version(
        &self,
        version: &ResumeVersion,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// How many applications reference this exact version (FK RESTRICT guard).
    fn version_usages(
        &self,
        version_id: EntityId,
    ) -> impl Future<Output = Result<u32, RepositoryError>> + Send;
    /// Deletes the version row; the caller guards usages and removes the file.
    fn delete_version(
        &self,
        version_id: EntityId,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// All versions with their resume name, for selectors.
    fn list_version_choices(
        &self,
    ) -> impl Future<Output = Result<Vec<VersionChoiceRow>, RepositoryError>> + Send;
    /// Default CV of a category (category_default_resumes).
    fn default_for_category(
        &self,
        category_id: EntityId,
    ) -> impl Future<Output = Result<Option<EntityId>, RepositoryError>> + Send;
    fn set_default_for_category(
        &self,
        category_id: EntityId,
        resume_id: EntityId,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}

pub struct ResumeEditor<R, S, C> {
    repository: R,
    store: S,
    clock: C,
}
impl<R: ResumeRepository, S: DocumentStore, C: Clock> ResumeEditor<R, S, C> {
    pub fn new(repository: R, store: S, clock: C) -> Self {
        Self {
            repository,
            store,
            clock,
        }
    }
    pub async fn create(&self, draft: ResumeDraft) -> Result<Resume, ServiceError> {
        let now = self.clock.now()?;
        let resume = Resume::new(EntityId::generate(), draft, None, now, now)?;
        self.repository.insert_resume(&resume).await?;
        Ok(resume)
    }
    pub async fn update(
        &self,
        before: &Resume,
        draft: ResumeDraft,
        archived: bool,
    ) -> Result<Resume, ServiceError> {
        let now = self.clock.now()?;
        let after = Resume::new(
            before.id(),
            draft,
            if archived {
                Some(before.archived_at().unwrap_or(now))
            } else {
                None
            },
            before.created_at(),
            now,
        )?;
        self.repository.update_resume(before, &after).await?;
        Ok(after)
    }
    pub async fn list(&self) -> Result<Vec<ResumeRow>, ServiceError> {
        Ok(self.repository.list_resumes().await?)
    }
    pub async fn versions(&self, resume_id: EntityId) -> Result<Vec<ResumeVersion>, ServiceError> {
        Ok(self.repository.resume_versions(resume_id).await?)
    }
    pub async fn usages(&self, version_id: EntityId) -> Result<u32, ServiceError> {
        Ok(self.repository.version_usages(version_id).await?)
    }
    /// Refuses to delete a version still referenced by an application, then removes row and file.
    pub async fn delete_version(&self, version: &ResumeVersion) -> Result<(), ServiceError> {
        if self.repository.version_usages(version.id()).await? > 0 {
            return Err(RepositoryError::Reference.into());
        }
        self.repository.delete_version(version.id()).await?;
        let _ = self.store.remove(version.relative_path()).await;
        Ok(())
    }
    pub async fn delete_version_by_id(&self, version_id: EntityId) -> Result<(), ServiceError> {
        let version = self
            .repository
            .version(version_id)
            .await?
            .ok_or(RepositoryError::NotFound)?;
        self.delete_version(&version).await
    }
    async fn version_or_not_found(
        &self,
        version_id: EntityId,
    ) -> Result<ResumeVersion, ServiceError> {
        self.repository
            .version(version_id)
            .await?
            .ok_or_else(|| ServiceError::Repository(RepositoryError::NotFound))
    }
    /// Export: copy the immutable stored file to a user-chosen directory; the stored version is untouched.
    pub async fn export_version(
        &self,
        version_id: EntityId,
        dest_dir: &Path,
    ) -> Result<std::path::PathBuf, ServiceError> {
        let version = self.version_or_not_found(version_id).await?;
        Ok(self
            .store
            .copy_out(version.relative_path(), version.original_name(), dest_dir)
            .await?)
    }
    /// External copy for opening with the associated application: lands in a private working dir.
    pub async fn prepare_external_copy(
        &self,
        version_id: EntityId,
        work_dir: &Path,
    ) -> Result<std::path::PathBuf, ServiceError> {
        let version = self.version_or_not_found(version_id).await?;
        Ok(self
            .store
            .copy_out(version.relative_path(), version.original_name(), work_dir)
            .await?)
    }
    pub async fn version_choices(&self) -> Result<Vec<VersionChoiceRow>, ServiceError> {
        Ok(self.repository.list_version_choices().await?)
    }
    pub async fn default_for_category(
        &self,
        category_id: EntityId,
    ) -> Result<Option<EntityId>, ServiceError> {
        Ok(self.repository.default_for_category(category_id).await?)
    }
    pub async fn set_default_for_category(
        &self,
        category_id: EntityId,
        resume_id: EntityId,
    ) -> Result<(), ServiceError> {
        self.repository
            .set_default_for_category(category_id, resume_id)
            .await?;
        Ok(())
    }
    /// Validates the source name, stores the bytes atomically, then inserts the version row;
    /// a database failure removes the stored file so no orphan remains.
    pub async fn import_version(
        &self,
        resume_id: EntityId,
        source: &Path,
        max_bytes: u64,
    ) -> Result<ResumeVersion, ServiceError> {
        let file_name = source
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        let extension = resume_extension(&file_name)
            .ok_or_else(|| DocumentError::Extension(file_name.clone()))?;
        let versions = self.repository.resume_versions(resume_id).await?;
        let version_number = versions
            .iter()
            .map(|version| version.version_number())
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(RepositoryError::Constraint)?;
        let relative_path = build_relative_path(resume_id, version_number, extension);
        if !is_valid_relative_path(&relative_path) {
            return Err(DocumentError::UnsafePath.into());
        }
        let receipt = self
            .store
            .import_atomic(source, &relative_path, max_bytes)
            .await?;
        let version = ResumeVersion::new(
            EntityId::generate(),
            resume_id,
            version_number,
            relative_path.clone(),
            file_name,
            receipt.sha256,
            receipt.size_bytes,
            self.clock.now()?,
        )?;
        if let Err(error) = self.repository.insert_version(&version).await {
            let _ = self.store.remove(&relative_path).await;
            return Err(error.into());
        }
        Ok(version)
    }
}
