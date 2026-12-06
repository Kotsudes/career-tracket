//! Use cases and capability ports; no SQL, Windows or GPUI dependencies.
mod catalog;
mod preferences;
pub use catalog::{
    ApplicationRepository, ApplicationService, CatalogRepository, Category, Clock, ClockError,
    Company, CompanyService, RepositoryError, ServiceError,
};
pub use preferences::{Appearance, PreferencesRepository};
mod workspace;
pub use workspace::{WorkspaceRepository, WorkspaceSummary};
mod manage_applications;
mod manage_catalog;
mod manage_contacts;
pub use manage_applications::{
    ApplicationAdministration, ApplicationEditor, ApplicationPage, ApplicationQuery,
    ApplicationRow, ApplicationSort, EventEntry, PAGE_SIZE, SortColumn, SortDirection,
    StatusHistoryEntry, select_applications,
};
pub use manage_catalog::{
    Catalog, CatalogAdministration, CatalogService, CategoryInput, CompanyInput,
};
pub use manage_contacts::{
    CONTACT_PAGE_SIZE, ContactAdministration, ContactEditor, ContactPage, ContactQuery,
    ContactRepository, ContactRow, ContactService, select_contacts,
};
mod manage_interviews;
pub use manage_interviews::{
    InterviewAdministration, InterviewEditor, UpcomingInterview, interview_event_note,
};
mod manage_reminders;
pub use manage_reminders::{ReminderAdministration, ReminderEditor};
mod manage_resumes;
pub use manage_resumes::{
    DocumentError, DocumentStore, ImportReceipt, ResumeEditor, ResumeRepository, ResumeRow,
    VersionChoiceRow,
};

#[derive(Debug, thiserror::Error)]
#[error("Windows capability failed: {0}")]
pub struct PlatformError(String);

impl PlatformError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

pub trait NotificationService {
    fn show(&self, title: &str, body: &str) -> Result<(), PlatformError>;
}

pub trait AutoStartService {
    fn command(&self, executable: &std::path::Path) -> Result<String, PlatformError>;
    fn current(&self) -> Result<Option<String>, PlatformError>;
    fn enable(&self, executable: &std::path::Path) -> Result<(), PlatformError>;
    fn disable(&self) -> Result<(), PlatformError>;
}
