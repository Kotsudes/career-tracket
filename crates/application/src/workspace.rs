use crate::RepositoryError;
use std::future::Future;
/// Counts for the shell's real empty states; business KPIs are separate phase 7 work.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct WorkspaceSummary {
    pub applications: i64,
    pub contacts: i64,
    pub interviews: i64,
    pub reminders: i64,
    pub resumes: i64,
    pub templates: i64,
}
pub trait WorkspaceRepository: Send + Sync {
    fn summary(&self) -> impl Future<Output = Result<WorkspaceSummary, RepositoryError>> + Send;
}
