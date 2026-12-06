use crate::{EntityId, UtcInstant, ValidationError, validate_web_url};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InterviewType {
    Hr,
    Technical,
    Manager,
    Test,
    #[default]
    Other,
}
impl InterviewType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hr => "hr",
            Self::Technical => "technical",
            Self::Manager => "manager",
            Self::Test => "test",
            Self::Other => "other",
        }
    }
}
impl fmt::Display for InterviewType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
impl FromStr for InterviewType {
    type Err = ValidationError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "hr" => Ok(Self::Hr),
            "technical" => Ok(Self::Technical),
            "manager" => Ok(Self::Manager),
            "test" => Ok(Self::Test),
            "other" => Ok(Self::Other),
            _ => Err(ValidationError::new("type", "Type d’entretien inconnu")),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InterviewState {
    #[default]
    Planned,
    Completed,
    Cancelled,
}
impl InterviewState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }
}
impl FromStr for InterviewState {
    type Err = ValidationError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "planned" => Ok(Self::Planned),
            "completed" => Ok(Self::Completed),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(ValidationError::new("status", "État inconnu")),
        }
    }
}

fn optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Editable interview fields; the instant stays UTC, the IANA zone is kept as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterviewDraft {
    pub title: String,
    pub kind: InterviewType,
    pub starts_at: UtcInstant,
    pub timezone: String,
    pub duration_minutes: Option<u32>,
    pub location: Option<String>,
    pub meeting_url: Option<String>,
    pub result: Option<String>,
    pub notes: String,
}
impl InterviewDraft {
    pub fn validated(mut self) -> Result<Self, ValidationError> {
        self.title = self.title.trim().to_owned();
        if self.title.is_empty() || self.title.len() > 200 {
            return Err(ValidationError::new(
                "title",
                "Le titre de l’entretien est obligatoire (200 caractères maximum)",
            ));
        }
        self.timezone = self.timezone.trim().to_owned();
        if self.timezone.is_empty()
            || self.timezone.len() > 64
            || !self
                .timezone
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'))
        {
            return Err(ValidationError::new(
                "timezone",
                "Fuseau IANA attendu (ex. Europe/Paris)",
            ));
        }
        if let Some(duration) = self.duration_minutes {
            if duration == 0 {
                return Err(ValidationError::new(
                    "duration_minutes",
                    "La durée doit être positive",
                ));
            }
        }
        self.location = optional(self.location);
        self.meeting_url = self
            .meeting_url
            .map(|value| validate_web_url("meeting_url", &value))
            .transpose()?;
        self.result = optional(self.result);
        self.notes = self.notes.trim_end().to_owned();
        Ok(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interview {
    id: EntityId,
    application_id: EntityId,
    draft: InterviewDraft,
    state: InterviewState,
    created_at: UtcInstant,
    updated_at: UtcInstant,
}
impl Interview {
    pub fn new(
        id: EntityId,
        application_id: EntityId,
        draft: InterviewDraft,
        state: InterviewState,
        created_at: UtcInstant,
        updated_at: UtcInstant,
    ) -> Result<Self, ValidationError> {
        if updated_at < created_at {
            return Err(ValidationError::new(
                "updated_at",
                "La modification précède la création",
            ));
        }
        Ok(Self {
            id,
            application_id,
            draft: draft.validated()?,
            state,
            created_at,
            updated_at,
        })
    }
    pub fn id(&self) -> EntityId {
        self.id
    }
    pub fn application_id(&self) -> EntityId {
        self.application_id
    }
    pub fn draft(&self) -> &InterviewDraft {
        &self.draft
    }
    pub fn state(&self) -> InterviewState {
        self.state
    }
    pub fn created_at(&self) -> UtcInstant {
        self.created_at
    }
    pub fn updated_at(&self) -> UtcInstant {
        self.updated_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draft_validates_title_timezone_duration_and_url() {
        let at: UtcInstant = "2026-12-10T09:00:00.000Z".parse().unwrap();
        let draft = InterviewDraft {
            title: "  Entretien RH ".into(),
            kind: InterviewType::Hr,
            starts_at: at,
            timezone: "Europe/Paris".into(),
            duration_minutes: Some(45),
            location: Some("Visio".into()),
            meeting_url: Some("https://meet.example.invalid/abc".into()),
            result: None,
            notes: String::new(),
        }
        .validated()
        .unwrap();
        assert_eq!(draft.title, "Entretien RH");
        let mut bad = draft.clone();
        bad.title = "   ".into();
        assert!(bad.validated().is_err());
        let mut bad = draft.clone();
        bad.timezone = "Europe/Paris<script>".into();
        assert!(bad.validated().is_err());
        let mut bad = draft.clone();
        bad.duration_minutes = Some(0);
        assert!(bad.validated().is_err());
        let mut bad = draft.clone();
        bad.meeting_url = Some("ftp://x".into());
        assert!(bad.validated().is_err());
        assert_eq!(
            "technical".parse::<InterviewType>().unwrap().as_str(),
            "technical"
        );
        assert_eq!(
            "cancelled".parse::<InterviewState>().unwrap(),
            InterviewState::Cancelled
        );
    }
}
