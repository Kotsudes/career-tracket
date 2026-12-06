//! Reminder rules and transactional generation/cancellation. Manual reminders are never touched
//! by the engine; automatic ones are fully derived from status, events and interviews.
use crate::{Clock, RepositoryError, ServiceError};
use career_domain::{EntityId, OffsetUnit, Reminder, ReminderRule, ReminderStatus, UtcInstant};
use std::future::Future;

pub trait ReminderAdministration: Send + Sync {
    fn list_rules(&self)
    -> impl Future<Output = Result<Vec<ReminderRule>, RepositoryError>> + Send;
    /// Updates a rule then regenerates automatic reminders for every application.
    fn update_rule(
        &self,
        rule_id: EntityId,
        offset_value: i32,
        offset_unit: OffsetUnit,
        enabled: bool,
        at: UtcInstant,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn list_reminders(
        &self,
        application_id: EntityId,
    ) -> impl Future<Output = Result<Vec<Reminder>, RepositoryError>> + Send;
    fn pending_reminders(
        &self,
    ) -> impl Future<Output = Result<Vec<Reminder>, RepositoryError>> + Send;
    fn add_manual_reminder(
        &self,
        reminder: &Reminder,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn set_reminder_status(
        &self,
        id: EntityId,
        status: ReminderStatus,
        at: UtcInstant,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Appends an event (response, follow_up, call…) and recalculates in the same transaction.
    fn log_event(
        &self,
        application_id: EntityId,
        kind: &str,
        notes: &str,
        at: UtcInstant,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Recomputes the automatic reminders of one application (status, events, interviews).
    fn recalculate_reminders(
        &self,
        application_id: EntityId,
        now: UtcInstant,
    ) -> impl Future<Output = Result<Vec<Reminder>, RepositoryError>> + Send;
    /// Transactionally leases due pending reminders (expired leases are reclaimed after a crash).
    /// Each claim increments `attempt_count`; reminders that reached `max_attempts` are skipped.
    fn claim_due_reminders(
        &self,
        now: UtcInstant,
        lease_ms: i64,
        max_attempts: u8,
    ) -> impl Future<Output = Result<Vec<Reminder>, RepositoryError>> + Send;
    /// Marks an in-flight reminder as delivered (delivery state is separate from business status).
    fn mark_delivered(
        &self,
        id: EntityId,
        now: UtcInstant,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Releases the lease after a failed delivery: back to pending, or failed once attempts are exhausted.
    fn mark_delivery_failed(
        &self,
        id: EntityId,
        now: UtcInstant,
        max_attempts: u8,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Postpones a reminder to a new instant and releases any lease (snooze keeps it pending).
    fn snooze_reminder(
        &self,
        id: EntityId,
        until: UtcInstant,
        now: UtcInstant,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}

pub struct ReminderEditor<R, C> {
    repository: R,
    clock: C,
}
impl<R: ReminderAdministration, C: Clock> ReminderEditor<R, C> {
    pub fn new(repository: R, clock: C) -> Self {
        Self { repository, clock }
    }
    pub async fn rules(&self) -> Result<Vec<ReminderRule>, ServiceError> {
        Ok(self.repository.list_rules().await?)
    }
    pub async fn update_rule(
        &self,
        rule_id: EntityId,
        offset_value: i32,
        offset_unit: OffsetUnit,
        enabled: bool,
    ) -> Result<(), ServiceError> {
        self.repository
            .update_rule(
                rule_id,
                offset_value,
                offset_unit,
                enabled,
                self.clock.now()?,
            )
            .await?;
        Ok(())
    }
    pub async fn reminders(&self, application_id: EntityId) -> Result<Vec<Reminder>, ServiceError> {
        Ok(self.repository.list_reminders(application_id).await?)
    }
    pub async fn pending(&self) -> Result<Vec<Reminder>, ServiceError> {
        Ok(self.repository.pending_reminders().await?)
    }
    pub async fn add_manual(
        &self,
        application_id: EntityId,
        title: String,
        due_at: UtcInstant,
    ) -> Result<Reminder, ServiceError> {
        let reminder = Reminder::manual(
            EntityId::generate(),
            application_id,
            title,
            due_at,
            self.clock.now()?,
        )?;
        self.repository.add_manual_reminder(&reminder).await?;
        Ok(reminder)
    }
    pub async fn set_status(
        &self,
        id: EntityId,
        status: ReminderStatus,
    ) -> Result<(), ServiceError> {
        self.repository
            .set_reminder_status(id, status, self.clock.now()?)
            .await?;
        Ok(())
    }
    pub async fn log_event(
        &self,
        application_id: EntityId,
        kind: &str,
        notes: &str,
    ) -> Result<(), ServiceError> {
        self.repository
            .log_event(application_id, kind, notes, self.clock.now()?)
            .await?;
        Ok(())
    }
    pub async fn recalculate(
        &self,
        application_id: EntityId,
    ) -> Result<Vec<Reminder>, ServiceError> {
        Ok(self
            .repository
            .recalculate_reminders(application_id, self.clock.now()?)
            .await?)
    }
    pub async fn claim_due(
        &self,
        lease_ms: i64,
        max_attempts: u8,
    ) -> Result<Vec<Reminder>, ServiceError> {
        Ok(self
            .repository
            .claim_due_reminders(self.clock.now()?, lease_ms, max_attempts)
            .await?)
    }
    pub async fn mark_delivered(&self, id: EntityId) -> Result<(), ServiceError> {
        Ok(self
            .repository
            .mark_delivered(id, self.clock.now()?)
            .await?)
    }
    pub async fn mark_delivery_failed(
        &self,
        id: EntityId,
        max_attempts: u8,
    ) -> Result<(), ServiceError> {
        Ok(self
            .repository
            .mark_delivery_failed(id, self.clock.now()?, max_attempts)
            .await?)
    }
    pub async fn snooze(&self, id: EntityId, until: UtcInstant) -> Result<(), ServiceError> {
        Ok(self
            .repository
            .snooze_reminder(id, until, self.clock.now()?)
            .await?)
    }
}
