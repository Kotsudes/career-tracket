use career_domain::{Application, ApplicationDraft, EntityId, Name, UtcInstant, ValidationError};
use std::future::Future;

#[derive(Debug, thiserror::Error)]
pub enum RepositoryError {
    #[error("Cet enregistrement n’existe plus")]
    NotFound,
    #[error("Cet enregistrement existe déjà")]
    Conflict,
    #[error("Une référence est absente ou encore utilisée")]
    Reference,
    #[error("Les données ne respectent pas les contraintes")]
    Constraint,
    #[error("Les données enregistrées sont invalides")]
    InvalidData(#[source] ValidationError),
    #[error("Le stockage est indisponible")]
    Unavailable(#[source] Box<dyn std::error::Error + Send + Sync>),
}
#[derive(Debug, thiserror::Error)]
#[error("L'horloge UTC est indisponible")]
pub struct ClockError(#[from] ValidationError);
pub trait Clock: Send + Sync {
    fn now(&self) -> Result<UtcInstant, ClockError>;
}

/// Immutable records returned by a repository; construction stays explicit.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Company {
    pub id: EntityId,
    pub name: Name,
    pub created_at: UtcInstant,
    pub updated_at: UtcInstant,
    pub website: Option<String>,
    pub careers_url: Option<String>,
    pub sector: Option<String>,
    pub country: Option<String>,
    pub notes: String,
    pub archived_at: Option<UtcInstant>,
}
impl Company {
    pub fn new(id: EntityId, name: Name, at: UtcInstant) -> Self {
        Self {
            id,
            name,
            created_at: at,
            updated_at: at,
            website: None,
            careers_url: None,
            sector: None,
            country: None,
            notes: String::new(),
            archived_at: None,
        }
    }
}
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Category {
    pub id: EntityId,
    pub name: String,
    pub color: String,
    pub archived_at: Option<UtcInstant>,
}
impl Category {
    pub fn new(id: EntityId, name: String, color: String) -> Self {
        Self {
            id,
            name,
            color,
            archived_at: None,
        }
    }
}

pub trait CatalogRepository: Send + Sync {
    fn categories(&self) -> impl Future<Output = Result<Vec<Category>, RepositoryError>> + Send;
    fn companies(&self) -> impl Future<Output = Result<Vec<Company>, RepositoryError>> + Send;
    fn insert_company(
        &self,
        company: &Company,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}
pub trait ApplicationRepository: Send + Sync {
    /// Inserts the application and its initial status history in one transaction.
    fn insert_application(
        &self,
        application: &Application,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn application(
        &self,
        id: EntityId,
    ) -> impl Future<Output = Result<Option<Application>, RepositoryError>> + Send;
}

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error(transparent)]
    Validation(#[from] ValidationError),
    #[error(transparent)]
    Clock(#[from] ClockError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error(transparent)]
    Document(#[from] crate::manage_resumes::DocumentError),
}

pub struct CompanyService<R, C> {
    repository: R,
    clock: C,
}
impl<R: CatalogRepository, C: Clock> CompanyService<R, C> {
    pub fn new(repository: R, clock: C) -> Self {
        Self { repository, clock }
    }
    pub async fn create(&self, name: &str) -> Result<Company, ServiceError> {
        let name = Name::new(name)?;
        let company = Company::new(EntityId::generate(), name, self.clock.now()?);
        self.repository.insert_company(&company).await?;
        Ok(company)
    }
}
pub struct ApplicationService<R, C> {
    repository: R,
    clock: C,
}
impl<R: ApplicationRepository, C: Clock> ApplicationService<R, C> {
    pub fn new(repository: R, clock: C) -> Self {
        Self { repository, clock }
    }
    pub async fn create(&self, draft: ApplicationDraft) -> Result<Application, ServiceError> {
        let now = self.clock.now()?;
        let application = Application::new(EntityId::generate(), draft, now, now)?;
        self.repository.insert_application(&application).await?;
        Ok(application)
    }
}
