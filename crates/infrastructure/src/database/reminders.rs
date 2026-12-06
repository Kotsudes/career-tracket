//! Reminder engine: one transaction recomputes the automatic reminders of an application from
//! its status history, events and interviews. Manual reminders are never modified.
use super::{
    Database,
    repository::{failure, field, parse},
};
use career_application::{ReminderAdministration, RepositoryError};
use career_domain::{
    EntityId, OffsetUnit, Reminder, ReminderOrigin, ReminderRule, ReminderStatus, RuleEventType,
    UtcInstant,
};
use sqlx::{Sqlite, Transaction, sqlite::SqliteRow};

fn read_rule(row: &SqliteRow) -> Result<ReminderRule, RepositoryError> {
    Ok(ReminderRule {
        id: parse(field(row, "id")?)?,
        event_type: parse(field::<String>(row, "event_type")?)?,
        offset_value: field::<i64>(row, "offset_value")?.try_into().map_err(|_| {
            RepositoryError::InvalidData(career_domain::ValidationError::new(
                "offset_value",
                "offset invalide",
            ))
        })?,
        offset_unit: parse(field::<String>(row, "offset_unit")?)?,
        enabled: field::<i64>(row, "enabled")? != 0,
        config_json: field(row, "config_json")?,
        updated_at: parse(field(row, "updated_at")?)?,
    })
}

fn read_reminder(row: &SqliteRow) -> Result<Reminder, RepositoryError> {
    Ok(Reminder {
        id: parse(field(row, "id")?)?,
        application_id: parse(field(row, "application_id")?)?,
        interview_id: field::<Option<String>>(row, "interview_id")?
            .map(|value| value.parse())
            .transpose()
            .map_err(RepositoryError::InvalidData)?,
        rule_id: field::<Option<String>>(row, "rule_id")?
            .map(|value| value.parse())
            .transpose()
            .map_err(RepositoryError::InvalidData)?,
        origin: match field::<String>(row, "origin")?.as_str() {
            "manual" => ReminderOrigin::Manual,
            _ => ReminderOrigin::Automatic,
        },
        title: field(row, "title")?,
        due_at: parse(field(row, "due_at")?)?,
        status: parse(field::<String>(row, "status")?)?,
        dedup_key: field(row, "dedup_key")?,
        created_at: parse(field(row, "created_at")?)?,
        updated_at: parse(field(row, "updated_at")?)?,
    })
}

const TERMINAL: &[&str] = &["accepted", "rejected", "withdrawn"];
const AWAITING_RESPONSE: &[&str] = &["applied", "waiting", "interviewing", "offer_received"];
const EVENT_KINDS: &[&str] = &[
    "applied",
    "response",
    "call",
    "email",
    "follow_up",
    "note",
    "interview",
    "status_change",
];

struct Desired {
    rule_id: EntityId,
    interview_id: Option<EntityId>,
    dedup_key: String,
    title: String,
    due_at: UtcInstant,
}

async fn max_follow_ups(tx: &mut Transaction<'_, Sqlite>) -> Result<u32, RepositoryError> {
    let row = sqlx::query("SELECT value_json FROM settings WHERE key='reminders.max_follow_ups'")
        .fetch_optional(&mut **tx)
        .await
        .map_err(failure)?;
    Ok(row
        .and_then(|row| field::<String>(&row, "value_json").ok())
        .and_then(|json| json.parse::<u32>().ok())
        .unwrap_or(2))
}

/// Recomputes automatic reminders inside the caller's transaction.
pub(super) async fn recalculate_reminders_tx(
    tx: &mut Transaction<'_, Sqlite>,
    application_id: EntityId,
    now: UtcInstant,
) -> Result<Vec<Reminder>, RepositoryError> {
    let app_row = sqlx::query("SELECT status,title,created_at FROM applications WHERE id=?")
        .bind(application_id.to_string())
        .fetch_optional(&mut **tx)
        .await
        .map_err(failure)?
        .ok_or(RepositoryError::NotFound)?;
    let status: String = field(&app_row, "status")?;
    let app_title: String = field(&app_row, "title")?;
    let created_at: UtcInstant = parse(field(&app_row, "created_at")?)?;
    let rules = sqlx::query("SELECT * FROM reminder_rules WHERE enabled=1 ORDER BY event_type")
        .fetch_all(&mut **tx)
        .await
        .map_err(failure)?
        .into_iter()
        .map(|row| read_rule(&row))
        .collect::<Result<Vec<_>, _>>()?;
    let events = sqlx::query("SELECT id,type,occurred_at FROM application_events WHERE application_id=? ORDER BY occurred_at,rowid")
        .bind(application_id.to_string())
        .fetch_all(&mut **tx)
        .await
        .map_err(failure)?;
    let interviews = sqlx::query("SELECT id,title,starts_at,status,updated_at FROM interviews WHERE application_id=? ORDER BY starts_at,rowid")
        .bind(application_id.to_string())
        .fetch_all(&mut **tx)
        .await
        .map_err(failure)?;
    let applied_at: Option<UtcInstant> = sqlx::query(
        "SELECT changed_at FROM application_status_history WHERE application_id=? AND new_status='applied' ORDER BY changed_at,rowid LIMIT 1",
    )
    .bind(application_id.to_string())
    .fetch_optional(&mut **tx)
    .await
    .map_err(failure)?
    .map(|row| parse(field::<String>(&row, "changed_at")?))
    .transpose()?;

    let terminal = TERMINAL.contains(&status.as_str());
    let has_response = events.iter().any(|row| {
        field::<String>(row, "type")
            .map(|k| k == "response")
            .unwrap_or(false)
    });
    let max_follow_ups = max_follow_ups(tx).await?;

    let mut desired: Vec<Desired> = Vec::new();
    for rule in &rules {
        let mut push =
            |interview_id: Option<EntityId>, dedup: String, title: String, due_at: UtcInstant| {
                desired.push(Desired {
                    rule_id: rule.id,
                    interview_id,
                    dedup_key: dedup,
                    title,
                    due_at,
                });
            };
        match rule.event_type {
            RuleEventType::Saved => {
                if !terminal && status == "saved" {
                    if let Some(due) = rule.due_after(created_at) {
                        push(
                            None,
                            format!("rule:{}:app:{application_id}", rule.id),
                            format!("Candidature à envoyer : {app_title}"),
                            due,
                        );
                    }
                }
            }
            RuleEventType::Applied => {
                if !terminal && !has_response && AWAITING_RESPONSE.contains(&status.as_str()) {
                    if let Some(due) = rule.due_after(applied_at.unwrap_or(created_at)) {
                        push(
                            None,
                            format!("rule:{}:app:{application_id}", rule.id),
                            format!("Relancer : {app_title}"),
                            due,
                        );
                    }
                }
            }
            RuleEventType::FollowUp => {
                if !terminal && !has_response {
                    let follow_ups = events
                        .iter()
                        .filter(|row| {
                            field::<String>(row, "type")
                                .map(|k| k == "follow_up")
                                .unwrap_or(false)
                        })
                        .take(max_follow_ups as usize);
                    for event in follow_ups {
                        let event_id: EntityId = parse(field(event, "id")?)?;
                        let at: UtcInstant = parse(field(event, "occurred_at")?)?;
                        if let Some(due) = rule.due_after(at) {
                            push(
                                None,
                                format!("rule:{}:event:{event_id}", rule.id),
                                format!("Relance sans réponse : {app_title}"),
                                due,
                            );
                        }
                    }
                }
            }
            RuleEventType::InterviewBefore24h | RuleEventType::InterviewBefore1h => {
                for row in &interviews {
                    if field::<String>(row, "status")? != "planned" {
                        continue;
                    }
                    let interview_id: EntityId = parse(field(row, "id")?)?;
                    let title: String = field(row, "title")?;
                    let starts_at: UtcInstant = parse(field(row, "starts_at")?)?;
                    if let Some(due) = rule.due_after(starts_at) {
                        let label = if rule.event_type == RuleEventType::InterviewBefore24h {
                            "J-1"
                        } else {
                            "H-1"
                        };
                        push(
                            Some(interview_id),
                            format!("rule:{}:interview:{interview_id}", rule.id),
                            format!("Entretien {label} : {title}"),
                            due,
                        );
                    }
                }
            }
            RuleEventType::InterviewCompleted => {
                for row in &interviews {
                    if field::<String>(row, "status")? != "completed" {
                        continue;
                    }
                    let interview_id: EntityId = parse(field(row, "id")?)?;
                    let title: String = field(row, "title")?;
                    let updated: UtcInstant = parse(field(row, "updated_at")?)?;
                    if !terminal {
                        if let Some(due) = rule.due_after(updated) {
                            push(
                                Some(interview_id),
                                format!("rule:{}:interview:{interview_id}", rule.id),
                                format!("Retour après entretien : {title}"),
                                due,
                            );
                        }
                    }
                }
            }
            RuleEventType::InterviewNoResponse => {
                if !terminal && !has_response {
                    for row in &interviews {
                        if field::<String>(row, "status")? != "completed" {
                            continue;
                        }
                        let interview_id: EntityId = parse(field(row, "id")?)?;
                        let title: String = field(row, "title")?;
                        let updated: UtcInstant = parse(field(row, "updated_at")?)?;
                        if let Some(due) = rule.due_after(updated) {
                            push(
                                Some(interview_id),
                                format!("rule:{}:interview:{interview_id}", rule.id),
                                format!("Toujours pas de retour : {title}"),
                                due,
                            );
                        }
                    }
                }
            }
            RuleEventType::OfferDeadline => {
                // No deadline field on applications yet: the rule stays inert until T5.x adds it.
            }
        }
    }

    // Cancel every pending automatic reminder of the application; desired ones are reactivated
    // by the upsert below, so the recalculation stays idempotent within this transaction.
    sqlx::query(
        "UPDATE reminders SET status='cancelled',updated_at=? WHERE application_id=? AND origin='automatic' AND status='pending'",
    )
    .bind(now.to_string())
    .bind(application_id.to_string())
    .execute(&mut **tx)
    .await
    .map_err(failure)?;

    // Upsert desired reminders; a cancelled row with the same dedup key is reactivated.
    for item in &desired {
        sqlx::query(
            "INSERT INTO reminders(id,application_id,interview_id,rule_id,origin,title,due_at,status,delivery_status,dedup_key,created_at,updated_at) VALUES(?,?,?,?, 'automatic',?,?,'pending','pending',?,?,?) ON CONFLICT(dedup_key) DO UPDATE SET status='pending',due_at=excluded.due_at,title=excluded.title,interview_id=excluded.interview_id,updated_at=excluded.updated_at WHERE reminders.status='cancelled'",
        )
        .bind(EntityId::generate().to_string())
        .bind(application_id.to_string())
        .bind(item.interview_id.map(|id| id.to_string()))
        .bind(item.rule_id.to_string())
        .bind(item.title.clone())
        .bind(item.due_at.to_string())
        .bind(item.dedup_key.clone())
        .bind(now.to_string())
        .bind(now.to_string())
        .execute(&mut **tx)
        .await
        .map_err(failure)?;
    }

    sqlx::query("SELECT * FROM reminders WHERE application_id=? ORDER BY due_at,rowid")
        .bind(application_id.to_string())
        .fetch_all(&mut **tx)
        .await
        .map_err(failure)?
        .into_iter()
        .map(|row| read_reminder(&row))
        .collect()
}

impl ReminderAdministration for Database {
    async fn list_rules(&self) -> Result<Vec<ReminderRule>, RepositoryError> {
        sqlx::query("SELECT * FROM reminder_rules ORDER BY event_type")
            .fetch_all(&self.pool)
            .await
            .map_err(failure)?
            .into_iter()
            .map(|row| read_rule(&row))
            .collect()
    }
    async fn update_rule(
        &self,
        rule_id: EntityId,
        offset_value: i32,
        offset_unit: OffsetUnit,
        enabled: bool,
        at: UtcInstant,
    ) -> Result<(), RepositoryError> {
        let mut transaction = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(failure)?;
        let result = sqlx::query(
            "UPDATE reminder_rules SET offset_value=?,offset_unit=?,enabled=?,updated_at=? WHERE id=?",
        )
        .bind(i64::from(offset_value))
        .bind(offset_unit.as_str())
        .bind(if enabled { 1 } else { 0 })
        .bind(at.to_string())
        .bind(rule_id.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(failure)?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::NotFound);
        }
        // Regenerate everywhere: offsets and enabled flags change due dates globally.
        let ids = sqlx::query("SELECT id FROM applications")
            .fetch_all(&mut *transaction)
            .await
            .map_err(failure)?
            .into_iter()
            .map(|row| parse(field::<String>(&row, "id")?))
            .collect::<Result<Vec<EntityId>, _>>()?;
        for id in ids {
            recalculate_reminders_tx(&mut transaction, id, at).await?;
        }
        transaction.commit().await.map_err(failure)
    }
    async fn list_reminders(
        &self,
        application_id: EntityId,
    ) -> Result<Vec<Reminder>, RepositoryError> {
        sqlx::query("SELECT * FROM reminders WHERE application_id=? ORDER BY due_at,rowid")
            .bind(application_id.to_string())
            .fetch_all(&self.pool)
            .await
            .map_err(failure)?
            .into_iter()
            .map(|row| read_reminder(&row))
            .collect()
    }
    async fn pending_reminders(&self) -> Result<Vec<Reminder>, RepositoryError> {
        sqlx::query("SELECT * FROM reminders WHERE status='pending' ORDER BY due_at,rowid")
            .fetch_all(&self.pool)
            .await
            .map_err(failure)?
            .into_iter()
            .map(|row| read_reminder(&row))
            .collect()
    }
    async fn add_manual_reminder(&self, reminder: &Reminder) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO reminders(id,application_id,interview_id,rule_id,origin,title,due_at,status,delivery_status,dedup_key,created_at,updated_at) VALUES(?,?,NULL,NULL,'manual',?,?,'pending','pending',NULL,?,?)",
        )
        .bind(reminder.id.to_string())
        .bind(reminder.application_id.to_string())
        .bind(reminder.title.clone())
        .bind(reminder.due_at.to_string())
        .bind(reminder.created_at.to_string())
        .bind(reminder.updated_at.to_string())
        .execute(&self.pool)
        .await
        .map_err(failure)?;
        Ok(())
    }
    async fn set_reminder_status(
        &self,
        id: EntityId,
        status: ReminderStatus,
        at: UtcInstant,
    ) -> Result<(), RepositoryError> {
        let completed_at = if status == ReminderStatus::Completed {
            Some(at.to_string())
        } else {
            None
        };
        let result = sqlx::query(
            "UPDATE reminders SET status=?,completed_at=?,updated_at=? WHERE id=? AND status='pending'",
        )
        .bind(status.as_str())
        .bind(completed_at)
        .bind(at.to_string())
        .bind(id.to_string())
        .execute(&self.pool)
        .await
        .map_err(failure)?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::NotFound);
        }
        Ok(())
    }
    async fn log_event(
        &self,
        application_id: EntityId,
        kind: &str,
        notes: &str,
        at: UtcInstant,
    ) -> Result<(), RepositoryError> {
        if !EVENT_KINDS.contains(&kind) {
            return Err(RepositoryError::Constraint);
        }
        let mut transaction = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(failure)?;
        sqlx::query("INSERT INTO application_events(id,application_id,contact_id,type,occurred_at,notes,created_at,updated_at) VALUES(?,?,NULL,?,?,?,?,?)")
            .bind(EntityId::generate().to_string())
            .bind(application_id.to_string())
            .bind(kind)
            .bind(at.to_string())
            .bind(notes.to_owned())
            .bind(at.to_string())
            .bind(at.to_string())
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
        recalculate_reminders_tx(&mut transaction, application_id, at).await?;
        transaction.commit().await.map_err(failure)
    }
    async fn recalculate_reminders(
        &self,
        application_id: EntityId,
        now: UtcInstant,
    ) -> Result<Vec<Reminder>, RepositoryError> {
        let mut transaction = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(failure)?;
        let reminders = recalculate_reminders_tx(&mut transaction, application_id, now).await?;
        transaction.commit().await.map_err(failure)?;
        Ok(reminders)
    }
    async fn claim_due_reminders(
        &self,
        now: UtcInstant,
        lease_ms: i64,
        max_attempts: u8,
    ) -> Result<Vec<Reminder>, RepositoryError> {
        let mut transaction = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(failure)?;
        let lease_until = now.to_millis().saturating_add(lease_ms);
        let candidates = sqlx::query(
            "SELECT id FROM reminders WHERE status='pending' AND due_at<=? AND attempt_count<? AND delivery_status IN ('pending','in_flight') AND (lease_until IS NULL OR lease_until<=?) ORDER BY due_at,rowid",
        )
        .bind(now.to_string())
        .bind(i64::from(max_attempts))
        .bind(now.to_string())
        .fetch_all(&mut *transaction)
        .await
        .map_err(failure)?;
        let mut claimed = Vec::new();
        for row in candidates {
            let id: EntityId = parse(field::<String>(&row, "id")?)?;
            // A pending row is claimable; an in_flight row is reclaimable only once its lease expired.
            let result = sqlx::query(
                "UPDATE reminders SET delivery_status='in_flight',lease_until=?,attempt_count=attempt_count+1,updated_at=? WHERE id=? AND status='pending' AND attempt_count<? AND ((delivery_status='pending' AND (lease_until IS NULL OR lease_until<=?)) OR (delivery_status='in_flight' AND lease_until<=?))",
            )
            .bind(
                UtcInstant::from_millis(lease_until)
                    .map_err(RepositoryError::InvalidData)?
                    .to_string(),
            )
            .bind(now.to_string())
            .bind(id.to_string())
            .bind(i64::from(max_attempts))
            .bind(now.to_string())
            .bind(now.to_string())
            .execute(&mut *transaction)
            .await
            .map_err(failure)?;
            if result.rows_affected() == 1 {
                let row = sqlx::query("SELECT * FROM reminders WHERE id=?")
                    .bind(id.to_string())
                    .fetch_one(&mut *transaction)
                    .await
                    .map_err(failure)?;
                claimed.push(read_reminder(&row)?);
            }
        }
        transaction.commit().await.map_err(failure)?;
        Ok(claimed)
    }
    async fn mark_delivered(&self, id: EntityId, now: UtcInstant) -> Result<(), RepositoryError> {
        let result = sqlx::query(
            "UPDATE reminders SET delivery_status='delivered',delivered_at=?,lease_until=NULL,updated_at=? WHERE id=? AND delivery_status='in_flight'",
        )
        .bind(now.to_string())
        .bind(now.to_string())
        .bind(id.to_string())
        .execute(&self.pool)
        .await
        .map_err(failure)?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::NotFound);
        }
        Ok(())
    }
    async fn mark_delivery_failed(
        &self,
        id: EntityId,
        now: UtcInstant,
        max_attempts: u8,
    ) -> Result<(), RepositoryError> {
        let row = sqlx::query(
            "SELECT attempt_count FROM reminders WHERE id=? AND delivery_status='in_flight'",
        )
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(failure)?
        .ok_or(RepositoryError::NotFound)?;
        let attempts = field::<i64>(&row, "attempt_count")?;
        let status = if attempts >= i64::from(max_attempts) {
            "failed"
        } else {
            "pending"
        };
        sqlx::query("UPDATE reminders SET delivery_status=?,lease_until=NULL,updated_at=? WHERE id=? AND delivery_status='in_flight'")
            .bind(status)
            .bind(now.to_string())
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(failure)?;
        Ok(())
    }
    async fn snooze_reminder(
        &self,
        id: EntityId,
        until: UtcInstant,
        now: UtcInstant,
    ) -> Result<(), RepositoryError> {
        let result = sqlx::query(
            "UPDATE reminders SET due_at=?,delivery_status='pending',lease_until=NULL,updated_at=? WHERE id=? AND status='pending'",
        )
        .bind(until.to_string())
        .bind(now.to_string())
        .bind(id.to_string())
        .execute(&self.pool)
        .await
        .map_err(failure)?;
        if result.rows_affected() == 0 {
            return Err(RepositoryError::NotFound);
        }
        Ok(())
    }
}
