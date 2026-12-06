//! Phase 0 delivery probe, deliberately separate from the future business scheduler.
use crate::probe::{ProbeError, ProbeStore};
use career_application::{NotificationService, PlatformError};
use std::time::Duration;
use tokio::sync::{mpsc, watch};

#[derive(Debug)]
pub enum DeliveryEvent {
    Accepted,
    Retry { attempt: u8, error: PlatformError },
    Exhausted { error: PlatformError },
    DatabaseError(ProbeError),
    ClockUnavailable,
}

/// One process owns the POC reminder. A restart resets the three-attempt budget,
/// but never removes the durable reminder or postpones its deadline.
pub struct PocScheduler<N> {
    store: ProbeStore,
    notification: N,
    attempts: u8,
    retry_at: i64,
}

impl<N: NotificationService> PocScheduler<N> {
    pub fn new(store: ProbeStore, notification: N) -> Self {
        Self {
            store,
            notification,
            attempts: 0,
            retry_at: i64::MIN,
        }
    }

    /// The caller supplies UTC seconds, making deadline and retry boundaries testable.
    pub async fn tick(&mut self, now: i64) -> Result<Option<DeliveryEvent>, ProbeError> {
        if self.attempts >= 3 || now < self.retry_at || !self.store.reminder_due(now).await? {
            return Ok(None);
        }
        self.attempts += 1;
        match self.notification.show(
            "Career Tracker — POC",
            "Rappel persistant arrivé à échéance",
        ) {
            Ok(()) => {
                // Crash between show and this write can duplicate a toast; no exactly-once claim.
                self.store.mark_delivered().await?;
                Ok(Some(DeliveryEvent::Accepted))
            }
            Err(error) => {
                self.retry_at = now.saturating_add(30);
                Ok(Some(if self.attempts == 3 {
                    DeliveryEvent::Exhausted { error }
                } else {
                    DeliveryEvent::Retry {
                        attempt: self.attempts,
                        error,
                    }
                }))
            }
        }
    }

    /// Keeps shutdown responsive during retry backoff and closes the pool before returning.
    pub async fn run(
        mut self,
        mut shutdown: watch::Receiver<bool>,
        events: mpsc::UnboundedSender<DeliveryEvent>,
    ) {
        loop {
            if *shutdown.borrow() {
                break;
            }
            tokio::select! {
                biased;
                _ = shutdown.changed() => break,
                _ = tokio::time::sleep(Duration::from_secs(1)) => {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                    let Ok(now) = now else { let _ = events.send(DeliveryEvent::ClockUnavailable); break; };
                    let Ok(now) = i64::try_from(now.as_secs()) else { let _ = events.send(DeliveryEvent::ClockUnavailable); break; };
                    let event = match self.tick(now).await {
                        Ok(event) => event,
                        Err(error) => Some(DeliveryEvent::DatabaseError(error)),
                    };
                    if let Some(event) = event {
                        let database_failed = matches!(event, DeliveryEvent::DatabaseError(_));
                        if events.send(event).is_err() || database_failed { break; }
                    }
                }
            }
        }
        self.store.close().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    struct NotificationProbe {
        calls: Arc<AtomicUsize>,
        failures: usize,
    }

    impl NotificationService for NotificationProbe {
        fn show(&self, _: &str, _: &str) -> Result<(), PlatformError> {
            if self.calls.fetch_add(1, Ordering::SeqCst) < self.failures {
                Err(PlatformError::new("Synthetic delivery failure"))
            } else {
                Ok(())
            }
        }
    }

    #[tokio::test]
    async fn deadline_restart_and_delivery_deduplication() -> Result<(), Box<dyn std::error::Error>>
    {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("probe.sqlite");
        let store = ProbeStore::open(&path).await?;
        store.schedule_once(100).await?;
        store.close().await;
        let store = ProbeStore::open(&path).await?;
        let calls = Arc::new(AtomicUsize::new(0));
        let mut scheduler = PocScheduler::new(
            store.clone(),
            NotificationProbe {
                calls: calls.clone(),
                failures: 0,
            },
        );
        assert!(scheduler.tick(99).await?.is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(matches!(
            scheduler.tick(150).await?,
            Some(DeliveryEvent::Accepted)
        ));
        assert!(scheduler.tick(151).await?.is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(store.reminder_status().await?, Some((100, true)));
        store.close().await;
        let store = ProbeStore::open(&path).await?;
        let mut restarted = PocScheduler::new(
            store.clone(),
            NotificationProbe {
                calls: calls.clone(),
                failures: 0,
            },
        );
        assert!(restarted.tick(200).await?.is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        store.close().await;
        Ok(())
    }

    #[tokio::test]
    async fn bounded_retry_preserves_reminder_and_shutdown_is_prompt()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let store = ProbeStore::open(&directory.path().join("probe.sqlite")).await?;
        store.schedule_once(100).await?;
        let calls = Arc::new(AtomicUsize::new(0));
        let mut scheduler = PocScheduler::new(
            store.clone(),
            NotificationProbe {
                calls: calls.clone(),
                failures: 3,
            },
        );
        assert!(matches!(
            scheduler.tick(100).await?,
            Some(DeliveryEvent::Retry { attempt: 1, .. })
        ));
        assert!(scheduler.tick(129).await?.is_none());
        assert!(matches!(
            scheduler.tick(130).await?,
            Some(DeliveryEvent::Retry { attempt: 2, .. })
        ));
        assert!(scheduler.tick(159).await?.is_none());
        assert!(matches!(
            scheduler.tick(160).await?,
            Some(DeliveryEvent::Exhausted { .. })
        ));
        assert!(scheduler.tick(1000).await?.is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(store.reminder_status().await?, Some((100, false)));
        let (shutdown, shutdown_receiver) = watch::channel(false);
        let (events, _) = mpsc::unbounded_channel();
        let worker = tokio::spawn(scheduler.run(shutdown_receiver, events));
        shutdown.send(true)?;
        tokio::time::timeout(Duration::from_secs(2), worker).await??;
        assert!(
            store.reminder_status().await.is_err(),
            "Shutdown must close SQLite"
        );
        Ok(())
    }

    #[tokio::test]
    async fn database_failure_never_reports_delivery() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let store = ProbeStore::open(&directory.path().join("probe.sqlite")).await?;
        store.close().await;
        let calls = Arc::new(AtomicUsize::new(0));
        let mut scheduler = PocScheduler::new(
            store,
            NotificationProbe {
                calls: calls.clone(),
                failures: 0,
            },
        );
        assert!(scheduler.tick(100).await.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        Ok(())
    }
}
