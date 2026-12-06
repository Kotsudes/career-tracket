//! Composition root: all filesystem/SQLite work is dispatched to the dedicated runtime.
use anyhow::{Context as _, Result, bail};
use career_application::{
    Appearance, Clock, PreferencesRepository, RepositoryError, WorkspaceRepository,
    WorkspaceSummary,
};
use career_application::{
    ApplicationAdministration, ApplicationEditor, ApplicationPage, ApplicationQuery,
    ApplicationRow, ContactAdministration, ContactEditor, ContactPage, ContactQuery, ContactRow,
    ContactService, EventEntry, InterviewEditor, ReminderEditor, ResumeEditor, ResumeRow,
    StatusHistoryEntry, UpcomingInterview, VersionChoiceRow,
};
use career_application::{
    ApplicationService, Catalog, CatalogAdministration, CatalogService, CategoryInput,
    CompanyInput, ServiceError,
};
use career_domain::{
    Application, ApplicationDraft, ContactDraft, EntityId, Interview, InterviewDraft,
    InterviewState, OffsetUnit, Reminder, ReminderRule, ReminderStatus, Resume, ResumeDraft,
    ResumeVersion, UtcInstant,
};
use career_infrastructure::{
    clock::SystemClock,
    database::{Database, DatabaseError},
    storage::{StorageNamespace, StoragePaths, product_paths},
};
use std::{ffi::OsString, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Mutex;

#[derive(Default)]
pub(crate) struct Options {
    pub directory: Option<PathBuf>,
    pub check_storage: bool,
    pub verify_shell: bool,
    pub verify_interviews: bool,
    pub verify_resumes: bool,
    pub expect_load_error: bool,
}
impl Options {
    fn parse(arguments: impl Iterator<Item = OsString>) -> Result<Self> {
        let mut options = Self::default();
        let mut arguments = arguments;
        while let Some(argument) = arguments.next() {
            match argument.to_str().context("Argument non reconnu")? {
                "--data-dir" => {
                    if options.directory.is_some() {
                        bail!("--data-dir fourni deux fois");
                    }
                    options.directory = Some(
                        arguments
                            .next()
                            .filter(|v| !v.is_empty())
                            .context("--data-dir exige un chemin")?
                            .into(),
                    );
                }
                "--check-storage" => options.check_storage = true,
                "--verify-shell" => options.verify_shell = true,
                "--verify-interviews" => options.verify_interviews = true,
                "--verify-resumes" => options.verify_resumes = true,
                "--expect-load-error" => options.expect_load_error = true,
                _ => bail!("Argument inconnu ; les options POC appartiennent à career-tracker-poc"),
            }
        }
        let checks = options.check_storage as u8
            + options.verify_shell as u8
            + options.verify_interviews as u8
            + options.verify_resumes as u8;
        if checks > 1 || (options.expect_load_error && !options.verify_shell) {
            bail!("Modes de contrôle incompatibles");
        }
        if checks == 1 && options.directory.is_none() {
            bail!("Les contrôles exigent un --data-dir isolé");
        }
        Ok(options)
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum LoadError {
    #[error(transparent)]
    Service(#[from] ServiceError),
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error(transparent)]
    Clock(#[from] career_application::ClockError),
}
pub(crate) struct Snapshot {
    pub appearance: Appearance,
    pub summary: WorkspaceSummary,
}
#[derive(Clone)]
pub(crate) enum CatalogMutation {
    SaveCompany(Option<EntityId>, CompanyInput),
    SaveCategory(Option<EntityId>, CategoryInput),
    DeleteCompany(EntityId),
    DeleteCategory(EntityId),
    ArchiveCompany(EntityId, bool),
    ArchiveCategory(EntityId, bool),
}
pub(crate) struct Services {
    paths: StoragePaths,
    store: career_infrastructure::storage::FileStore,
    database: Mutex<Option<Database>>,
}
impl Services {
    pub async fn catalog(&self) -> Result<Catalog, LoadError> {
        Ok(self.database().await?.catalog().await?)
    }
    pub async fn mutate_catalog(
        &self,
        mutation: CatalogMutation,
    ) -> Result<Option<EntityId>, LoadError> {
        let service = CatalogService::new(self.database().await?, SystemClock);
        match mutation {
            CatalogMutation::SaveCompany(id, input) => {
                Ok(Some(service.save_company(id, input).await?.id))
            }
            CatalogMutation::SaveCategory(id, input) => {
                Ok(Some(service.save_category(id, input).await?.id))
            }
            CatalogMutation::DeleteCompany(id) => {
                service.delete_company(id).await?;
                Ok(None)
            }
            CatalogMutation::DeleteCategory(id) => {
                service.delete_category(id).await?;
                Ok(None)
            }
            CatalogMutation::ArchiveCompany(id, value) => {
                service.archive_company(id, value).await?;
                Ok(Some(id))
            }
            CatalogMutation::ArchiveCategory(id, value) => {
                service.archive_category(id, value).await?;
                Ok(Some(id))
            }
        }
    }
    pub async fn save_application(
        &self,
        before: Option<Application>,
        draft: ApplicationDraft,
    ) -> Result<Application, LoadError> {
        let db = self.database().await?;
        Ok(match before {
            Some(before) => {
                ApplicationEditor::new(db, SystemClock)
                    .update(&before, draft)
                    .await?
            }
            None => {
                ApplicationService::new(db, SystemClock)
                    .create(draft)
                    .await?
            }
        })
    }
    pub async fn application_page(
        &self,
        query: &ApplicationQuery,
        offset: u32,
    ) -> Result<ApplicationPage, LoadError> {
        Ok(self
            .database()
            .await?
            .application_page(query, offset)
            .await?)
    }
    pub async fn application_row(&self, id: EntityId) -> Result<Option<ApplicationRow>, LoadError> {
        Ok(self.database().await?.application_row(id).await?)
    }
    pub async fn application_history(
        &self,
        id: EntityId,
    ) -> Result<Vec<StatusHistoryEntry>, LoadError> {
        Ok(ApplicationEditor::new(self.database().await?, SystemClock)
            .history(id)
            .await?)
    }
    pub async fn set_application_archived(
        &self,
        id: EntityId,
        archived: bool,
    ) -> Result<(), LoadError> {
        Ok(ApplicationEditor::new(self.database().await?, SystemClock)
            .set_archived(id, archived)
            .await?)
    }
    pub async fn contact_page(
        &self,
        query: &ContactQuery,
        offset: u32,
    ) -> Result<ContactPage, LoadError> {
        Ok(self.database().await?.contact_page(query, offset).await?)
    }
    pub async fn save_contact(
        &self,
        before: Option<career_domain::Contact>,
        draft: ContactDraft,
    ) -> Result<career_domain::Contact, LoadError> {
        let db = self.database().await?;
        Ok(match before {
            Some(before) => {
                ContactEditor::new(db, SystemClock)
                    .update(&before, draft)
                    .await?
            }
            None => ContactService::new(db, SystemClock).create(draft).await?,
        })
    }
    pub async fn contact_duplicates(
        &self,
        draft: ContactDraft,
        except: Option<EntityId>,
    ) -> Result<Vec<ContactRow>, LoadError> {
        Ok(self
            .database()
            .await?
            .contact_duplicates(&draft, except)
            .await?)
    }
    pub async fn delete_contact(&self, id: EntityId) -> Result<(), LoadError> {
        Ok(ContactEditor::new(self.database().await?, SystemClock)
            .delete(id)
            .await?)
    }
    pub async fn set_contact_archived(
        &self,
        id: EntityId,
        archived: bool,
    ) -> Result<(), LoadError> {
        Ok(ContactEditor::new(self.database().await?, SystemClock)
            .set_archived(id, archived)
            .await?)
    }
    pub async fn application_contacts(&self, id: EntityId) -> Result<Vec<ContactRow>, LoadError> {
        Ok(self.database().await?.application_contacts(id).await?)
    }
    pub async fn associate_contact(
        &self,
        application_id: EntityId,
        contact_id: EntityId,
    ) -> Result<(), LoadError> {
        Ok(ContactEditor::new(self.database().await?, SystemClock)
            .associate(application_id, contact_id)
            .await?)
    }
    pub async fn dissociate_contact(
        &self,
        application_id: EntityId,
        contact_id: EntityId,
    ) -> Result<(), LoadError> {
        Ok(ContactEditor::new(self.database().await?, SystemClock)
            .dissociate(application_id, contact_id)
            .await?)
    }
    pub async fn application_interviews(
        &self,
        application_id: EntityId,
    ) -> Result<Vec<Interview>, LoadError> {
        Ok(InterviewEditor::new(self.database().await?, SystemClock)
            .list(application_id)
            .await?)
    }
    pub async fn save_interview(
        &self,
        application_id: EntityId,
        before: Option<Interview>,
        draft: InterviewDraft,
        state: InterviewState,
    ) -> Result<Interview, LoadError> {
        let editor = InterviewEditor::new(self.database().await?, SystemClock);
        Ok(match before {
            Some(before) => editor.update(&before, draft, state).await?,
            None => editor.create(application_id, draft).await?,
        })
    }
    pub async fn upcoming_interviews(&self) -> Result<Vec<UpcomingInterview>, LoadError> {
        Ok(InterviewEditor::new(self.database().await?, SystemClock)
            .upcoming()
            .await?)
    }
    pub async fn reminder_rules(&self) -> Result<Vec<ReminderRule>, LoadError> {
        Ok(ReminderEditor::new(self.database().await?, SystemClock)
            .rules()
            .await?)
    }
    pub async fn update_reminder_rule(
        &self,
        rule_id: EntityId,
        offset_value: i32,
        offset_unit: OffsetUnit,
        enabled: bool,
    ) -> Result<(), LoadError> {
        Ok(ReminderEditor::new(self.database().await?, SystemClock)
            .update_rule(rule_id, offset_value, offset_unit, enabled)
            .await?)
    }
    pub async fn pending_reminders(&self) -> Result<Vec<Reminder>, LoadError> {
        Ok(ReminderEditor::new(self.database().await?, SystemClock)
            .pending()
            .await?)
    }
    pub async fn set_reminder_status(
        &self,
        id: EntityId,
        status: ReminderStatus,
    ) -> Result<(), LoadError> {
        Ok(ReminderEditor::new(self.database().await?, SystemClock)
            .set_status(id, status)
            .await?)
    }
    pub async fn snooze_reminder(&self, id: EntityId, until: UtcInstant) -> Result<(), LoadError> {
        Ok(ReminderEditor::new(self.database().await?, SystemClock)
            .snooze(id, until)
            .await?)
    }
    pub async fn recent_events(&self, limit: u32) -> Result<Vec<EventEntry>, LoadError> {
        Ok(ApplicationEditor::new(self.database().await?, SystemClock)
            .recent_events(limit)
            .await?)
    }
    pub async fn last_interaction(
        &self,
        application_id: EntityId,
    ) -> Result<Option<UtcInstant>, LoadError> {
        Ok(ApplicationEditor::new(self.database().await?, SystemClock)
            .last_interaction(application_id)
            .await?)
    }
    pub async fn resume_list(&self) -> Result<Vec<ResumeRow>, LoadError> {
        Ok(
            ResumeEditor::new(self.database().await?, self.store.clone(), SystemClock)
                .list()
                .await?,
        )
    }
    pub async fn save_resume(
        &self,
        before: Option<Resume>,
        draft: ResumeDraft,
        archived: bool,
    ) -> Result<Resume, LoadError> {
        let editor = ResumeEditor::new(self.database().await?, self.store.clone(), SystemClock);
        Ok(match before {
            Some(before) => editor.update(&before, draft, archived).await?,
            None => editor.create(draft).await?,
        })
    }
    pub async fn resume_versions(
        &self,
        resume_id: EntityId,
    ) -> Result<Vec<ResumeVersion>, LoadError> {
        Ok(
            ResumeEditor::new(self.database().await?, self.store.clone(), SystemClock)
                .versions(resume_id)
                .await?,
        )
    }
    pub async fn import_resume_version(
        &self,
        resume_id: EntityId,
        source: PathBuf,
    ) -> Result<ResumeVersion, LoadError> {
        Ok(
            ResumeEditor::new(self.database().await?, self.store.clone(), SystemClock)
                .import_version(resume_id, &source, career_domain::MAX_RESUME_BYTES)
                .await?,
        )
    }
    pub async fn version_usages(&self, version_id: EntityId) -> Result<u32, LoadError> {
        Ok(
            ResumeEditor::new(self.database().await?, self.store.clone(), SystemClock)
                .usages(version_id)
                .await?,
        )
    }
    pub async fn resume_version_choices(&self) -> Result<Vec<VersionChoiceRow>, LoadError> {
        Ok(
            ResumeEditor::new(self.database().await?, self.store.clone(), SystemClock)
                .version_choices()
                .await?,
        )
    }
    pub async fn default_resume_for_category(
        &self,
        category_id: EntityId,
    ) -> Result<Option<EntityId>, LoadError> {
        Ok(
            ResumeEditor::new(self.database().await?, self.store.clone(), SystemClock)
                .default_for_category(category_id)
                .await?,
        )
    }
    pub async fn set_default_resume(
        &self,
        category_id: EntityId,
        resume_id: EntityId,
    ) -> Result<(), LoadError> {
        Ok(
            ResumeEditor::new(self.database().await?, self.store.clone(), SystemClock)
                .set_default_for_category(category_id, resume_id)
                .await?,
        )
    }
    pub async fn delete_resume_version(&self, version_id: EntityId) -> Result<(), LoadError> {
        Ok(
            ResumeEditor::new(self.database().await?, self.store.clone(), SystemClock)
                .delete_version_by_id(version_id)
                .await?,
        )
    }
    pub async fn export_resume_version(
        &self,
        version_id: EntityId,
        dest_dir: PathBuf,
    ) -> Result<PathBuf, LoadError> {
        Ok(
            ResumeEditor::new(self.database().await?, self.store.clone(), SystemClock)
                .export_version(version_id, &dest_dir)
                .await?,
        )
    }
    pub async fn prepare_version_copy(
        &self,
        version_id: EntityId,
        work_dir: PathBuf,
    ) -> Result<PathBuf, LoadError> {
        Ok(
            ResumeEditor::new(self.database().await?, self.store.clone(), SystemClock)
                .prepare_external_copy(version_id, &work_dir)
                .await?,
        )
    }
    pub fn cache_dir(&self) -> PathBuf {
        self.paths.root().join("cache")
    }
    pub async fn application_duplicates(
        &self,
        draft: ApplicationDraft,
        except: Option<EntityId>,
    ) -> Result<Vec<ApplicationRow>, LoadError> {
        Ok(self
            .database()
            .await?
            .application_duplicates(&draft, except)
            .await?)
    }
    pub async fn delete_application(&self, id: EntityId) -> Result<(), LoadError> {
        Ok(ApplicationEditor::new(self.database().await?, SystemClock)
            .delete(id)
            .await?)
    }
    async fn database(&self) -> Result<Database, LoadError> {
        let mut owned = self.database.lock().await;
        if let Some(db) = owned.as_ref() {
            return Ok(db.clone());
        }
        let db = Database::open(&self.paths).await?;
        *owned = Some(db.clone());
        Ok(db)
    }
    pub async fn load(&self) -> Result<Snapshot, LoadError> {
        let db = self.database().await?;
        Ok(Snapshot {
            appearance: db.appearance().await?,
            summary: db.summary().await?,
        })
    }
    pub async fn set_appearance(&self, value: Appearance) -> Result<(), LoadError> {
        self.database()
            .await?
            .set_appearance(value, SystemClock.now()?)
            .await?;
        Ok(())
    }
    async fn close(&self) {
        if let Some(db) = self.database.lock().await.take() {
            db.close().await;
        }
    }
}
/// Durable reminder scheduler: polls at startup then every 30 s on the dedicated runtime.
/// Delivered reminders are handed to the returned channel for the UI (list + toast).
fn start_reminder_scheduler(
    services: &Arc<Services>,
    runtime: &tokio::runtime::Runtime,
) -> tokio::sync::mpsc::UnboundedReceiver<Reminder> {
    let services = services.clone();
    let (sink, receiver) = tokio::sync::mpsc::unbounded_channel();
    runtime.spawn(async move {
        let Ok(db) = services.database().await else {
            return;
        };
        let scheduler = career_infrastructure::scheduler::ReminderScheduler::new(
            db,
            career_infrastructure::clock::SystemClock,
            sink,
        );
        scheduler
            .run(career_infrastructure::scheduler::DEFAULT_POLL_INTERVAL)
            .await;
    });
    receiver
}

pub(crate) fn run() -> Result<()> {
    let options = Options::parse(std::env::args_os().skip(1))?;
    let paths = match options.directory.clone() {
        Some(root) => StoragePaths::new(root, StorageNamespace::Product),
        None => product_paths()?,
    };
    let services = Arc::new(Services {
        store: career_infrastructure::storage::FileStore::new(paths.root().to_path_buf()),
        paths,
        database: Mutex::new(None),
    });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let result = if options.check_storage {
        runtime.block_on(async {
            let snapshot = services.load().await?;
            println!(
                "Product storage ready; theme={}; applications={}",
                snapshot.appearance.as_str(),
                snapshot.summary.applications
            );
            Ok(())
        })
    } else {
        let delivered = start_reminder_scheduler(&services, &runtime);
        crate::shell::run(
            services.clone(),
            runtime.handle().clone(),
            options,
            delivered,
        )
    };
    runtime.block_on(services.close());
    runtime.shutdown_timeout(Duration::from_secs(2));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &[&str]) -> Result<Options> {
        Options::parse(args.iter().map(OsString::from))
    }
    #[test]
    fn product_cli_never_silently_accepts_poc_modes() {
        for args in [
            &["--self-check"][..],
            &["--reminder"],
            &["--autostart-enable"],
            &["--verify-shell"],
            &["--data-dir"],
            &["--expect-load-error"],
            &["--data-dir", "x", "--check-storage", "--verify-shell"],
        ] {
            assert!(parse(args).is_err());
        }
        assert!(parse(&[]).is_ok());
        assert!(parse(&["--data-dir", "isolated spaces", "--check-storage"]).is_ok());
    }
}
