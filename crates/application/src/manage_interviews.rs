//! Interview use cases: creation, reschedule, cancel/complete, all transactional with an event trail.
use crate::{Clock, RepositoryError, ServiceError};
use career_domain::{EntityId, Interview, InterviewDraft, InterviewState};
use std::future::Future;

/// A planned interview joined with the minimal application context for the échéances view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpcomingInterview {
    pub interview: Interview,
    pub application_title: String,
    pub company_name: Option<String>,
}

pub trait InterviewAdministration: Send + Sync {
    /// Inserts the interview and its history event in one transaction.
    fn insert_interview(
        &self,
        interview: &Interview,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Atomic update; reject a stale snapshot. Reschedule/cancel/complete write a history event.
    fn update_interview(
        &self,
        before: &Interview,
        after: &Interview,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn application_interviews(
        &self,
        application_id: EntityId,
    ) -> impl Future<Output = Result<Vec<Interview>, RepositoryError>> + Send;
    /// Planned interviews only (cancelled and completed excluded), soonest first.
    fn upcoming_interviews(
        &self,
    ) -> impl Future<Output = Result<Vec<UpcomingInterview>, RepositoryError>> + Send;
}

pub struct InterviewEditor<R, C> {
    repository: R,
    clock: C,
}
impl<R: InterviewAdministration, C: Clock> InterviewEditor<R, C> {
    pub fn new(repository: R, clock: C) -> Self {
        Self { repository, clock }
    }
    pub async fn create(
        &self,
        application_id: EntityId,
        draft: InterviewDraft,
    ) -> Result<Interview, ServiceError> {
        let now = self.clock.now()?;
        let interview = Interview::new(
            EntityId::generate(),
            application_id,
            draft,
            InterviewState::Planned,
            now,
            now,
        )?;
        self.repository.insert_interview(&interview).await?;
        Ok(interview)
    }
    pub async fn update(
        &self,
        before: &Interview,
        draft: InterviewDraft,
        state: InterviewState,
    ) -> Result<Interview, ServiceError> {
        let after = Interview::new(
            before.id(),
            before.application_id(),
            draft,
            state,
            before.created_at(),
            self.clock.now()?,
        )?;
        self.repository.update_interview(before, &after).await?;
        Ok(after)
    }
    pub async fn list(&self, application_id: EntityId) -> Result<Vec<Interview>, ServiceError> {
        Ok(self
            .repository
            .application_interviews(application_id)
            .await?)
    }
    pub async fn upcoming(&self) -> Result<Vec<UpcomingInterview>, ServiceError> {
        Ok(self.repository.upcoming_interviews().await?)
    }
}

/// History note written with each interview lifecycle event.
pub fn interview_event_note(before: Option<&Interview>, after: &Interview) -> String {
    match before {
        None => format!("Entretien planifié : {}", after.draft().title),
        Some(before) => {
            if before.draft().starts_at != after.draft().starts_at {
                format!(
                    "Entretien « {} » reporté au {}",
                    after.draft().title,
                    after.draft().starts_at
                )
            } else {
                match after.state() {
                    InterviewState::Cancelled => {
                        format!("Entretien « {} » annulé", after.draft().title)
                    }
                    InterviewState::Completed => {
                        format!("Entretien « {} » terminé", after.draft().title)
                    }
                    InterviewState::Planned => {
                        format!("Entretien « {} » modifié", after.draft().title)
                    }
                }
            }
        }
    }
}
