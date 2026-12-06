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
