//! Reminder rules and reminders. Instants are UTC; dedup keys make automatic generation idempotent.
use crate::{EntityId, UtcInstant, ValidationError};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleEventType {
    Saved,
    Applied,
    FollowUp,
    InterviewBefore24h,
    InterviewBefore1h,
    InterviewCompleted,
    InterviewNoResponse,
    OfferDeadline,
}
impl RuleEventType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Saved => "saved",
            Self::Applied => "applied",
            Self::FollowUp => "follow_up",
            Self::InterviewBefore24h => "interview_before_24h",
            Self::InterviewBefore1h => "interview_before_1h",
            Self::InterviewCompleted => "interview_completed",
            Self::InterviewNoResponse => "interview_no_response",
            Self::OfferDeadline => "offer_deadline",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Saved => "Candidature enregistrée",
            Self::Applied => "Envoyée sans réponse",
            Self::FollowUp => "Relance sans réponse",
            Self::InterviewBefore24h => "Entretien à J-1",
            Self::InterviewBefore1h => "Entretien à H-1",
            Self::InterviewCompleted => "Entretien terminé",
            Self::InterviewNoResponse => "Entretien terminé sans retour",
            Self::OfferDeadline => "Date limite de l’offre",
        }
    }
}
impl fmt::Display for RuleEventType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
impl FromStr for RuleEventType {
    type Err = ValidationError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(match value {
            "saved" => Self::Saved,
            "applied" => Self::Applied,
            "follow_up" => Self::FollowUp,
            "interview_before_24h" => Self::InterviewBefore24h,
            "interview_before_1h" => Self::InterviewBefore1h,
            "interview_completed" => Self::InterviewCompleted,
            "interview_no_response" => Self::InterviewNoResponse,
            "offer_deadline" => Self::OfferDeadline,
            _ => return Err(ValidationError::new("event_type", "Règle inconnue")),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffsetUnit {
    Days,
    Hours,
}
impl OffsetUnit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Days => "days",
            Self::Hours => "hours",
        }
    }
}
impl FromStr for OffsetUnit {
    type Err = ValidationError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "days" => Ok(Self::Days),
            "hours" => Ok(Self::Hours),
            _ => Err(ValidationError::new("offset_unit", "Unité inconnue")),
        }
    }
}

/// A configurable rule: `due = trigger instant + offset` (days = 24h blocks, deterministic).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReminderRule {
    pub id: EntityId,
    pub event_type: RuleEventType,
    pub offset_value: i32,
    pub offset_unit: OffsetUnit,
    pub enabled: bool,
    pub config_json: String,
    pub updated_at: UtcInstant,
}
impl ReminderRule {
    pub fn due_after(&self, trigger: UtcInstant) -> Option<UtcInstant> {
        let millis = match self.offset_unit {
            OffsetUnit::Days => i64::from(self.offset_value) * 24 * 60 * 60 * 1000,
            OffsetUnit::Hours => i64::from(self.offset_value) * 60 * 60 * 1000,
        };
        UtcInstant::from_millis(trigger.to_millis().checked_add(millis)?).ok()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReminderStatus {
    #[default]
    Pending,
    Completed,
    Cancelled,
}
impl ReminderStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }
}
impl FromStr for ReminderStatus {
    type Err = ValidationError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "pending" => Ok(Self::Pending),
            "completed" => Ok(Self::Completed),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(ValidationError::new("status", "État inconnu")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReminderOrigin {
    Manual,
    Automatic,
}
impl ReminderOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Automatic => "automatic",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reminder {
    pub id: EntityId,
    pub application_id: EntityId,
    pub interview_id: Option<EntityId>,
    pub rule_id: Option<EntityId>,
    pub origin: ReminderOrigin,
    pub title: String,
    pub due_at: UtcInstant,
    pub status: ReminderStatus,
    pub dedup_key: Option<String>,
    pub created_at: UtcInstant,
    pub updated_at: UtcInstant,
}
impl Reminder {
    /// Manual reminders are user-owned; automatic ones are fully derived and may be cancelled/regenerated.
    pub fn manual(
        id: EntityId,
        application_id: EntityId,
        title: String,
        due_at: UtcInstant,
        now: UtcInstant,
    ) -> Result<Self, ValidationError> {
        let title = title.trim().to_owned();
        if title.is_empty() || title.len() > 200 {
            return Err(ValidationError::new(
                "title",
                "Le titre du rappel est obligatoire (200 caractères maximum)",
            ));
        }
        Ok(Self {
            id,
            application_id,
            interview_id: None,
            rule_id: None,
            origin: ReminderOrigin::Manual,
            title,
            due_at,
            status: ReminderStatus::Pending,
            dedup_key: None,
            created_at: now,
            updated_at: now,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rule_offsets_and_dedup_roundtrip() {
        let rule = ReminderRule {
            id: EntityId::generate(),
            event_type: RuleEventType::Applied,
            offset_value: 7,
            offset_unit: OffsetUnit::Days,
            enabled: true,
            config_json: "{}".into(),
            updated_at: "2026-12-06T12:00:00.000Z".parse().unwrap(),
        };
        let trigger: UtcInstant = "2026-12-06T12:00:00.000Z".parse().unwrap();
        assert_eq!(
            rule.due_after(trigger).unwrap().to_string(),
            "2026-12-13T12:00:00.000Z"
        );
        let rule = ReminderRule {
            offset_value: -24,
            offset_unit: OffsetUnit::Hours,
            ..rule
        };
        assert_eq!(
            rule.due_after(trigger).unwrap().to_string(),
            "2026-12-05T12:00:00.000Z"
        );
        assert_eq!(
            "interview_before_1h".parse::<RuleEventType>().unwrap(),
            RuleEventType::InterviewBefore1h
        );
        assert_eq!("hours".parse::<OffsetUnit>().unwrap().as_str(), "hours");
        assert_eq!(
            "cancelled".parse::<ReminderStatus>().unwrap().as_str(),
            "cancelled"
        );
    }
}
