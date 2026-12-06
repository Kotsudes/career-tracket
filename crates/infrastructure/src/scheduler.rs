//! Durable reminder scheduler: a single owner polls due reminders, leases them transactionally,
//! delivers through a sink, then persists the delivery state. A crash between send and persist
//! may duplicate a notification (at-least-once) but never loses a reminder; expired leases are
//! reclaimed on a later pass, which also catches up reminders that came due while stopped.
use career_application::{Clock, ClockError, ReminderAdministration, RepositoryError};
use career_domain::{Reminder, UtcInstant};
use std::time::Duration;
use tokio::sync::mpsc;

pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(30);
pub const DEFAULT_LEASE: Duration = Duration::from_secs(60);
pub const DEFAULT_MAX_ATTEMPTS: u8 = 3;

#[derive(Debug, thiserror::Error)]
pub enum SchedulerError {
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error(transparent)]
    Clock(#[from] ClockError),
}

pub struct ReminderScheduler<R, C> {
    repository: R,
    clock: C,
    sink: mpsc::UnboundedSender<Reminder>,
    lease: Duration,
    max_attempts: u8,
}
impl<R: ReminderAdministration, C: Clock> ReminderScheduler<R, C> {
    pub fn new(repository: R, clock: C, sink: mpsc::UnboundedSender<Reminder>) -> Self {
        Self {
            repository,
            clock,
            sink,
            lease: DEFAULT_LEASE,
            max_attempts: DEFAULT_MAX_ATTEMPTS,
        }
    }
    pub fn with_options(mut self, lease: Duration, max_attempts: u8) -> Self {
        self.lease = lease;
        self.max_attempts = max_attempts;
        self
    }
    /// One polling pass at an explicit instant (deterministic in tests).
    pub async fn poll_once_at(&self, now: UtcInstant) -> Result<usize, SchedulerError> {
        let claimed = self
            .repository
            .claim_due_reminders(now, self.lease.as_millis() as i64, self.max_attempts)
            .await?;
        for reminder in &claimed {
            if self.sink.send(reminder.clone()).is_ok() {
                self.repository.mark_delivered(reminder.id, now).await?;
            } else {
                self.repository
                    .mark_delivery_failed(reminder.id, now, self.max_attempts)
                    .await?;
            }
        }
        Ok(claimed.len())
    }
    pub async fn poll_once(&self) -> Result<usize, SchedulerError> {
        let now = self.clock.now()?;
        self.poll_once_at(now).await
    }
    /// Polls immediately, then every `poll_interval`. Delivery errors are retried on later passes.
    pub async fn run(&self, poll_interval: Duration) -> ! {
        loop {
            if let Err(error) = self.poll_once().await {
                eprintln!("scheduler: poll failed: {error}");
            }
            tokio::time::sleep(poll_interval).await;
        }
    }
}
