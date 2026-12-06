use crate::{ApplicationFields, CivilDate, EntityId, Name, UtcInstant, ValidationError};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ApplicationStatus {
    #[default]
    Saved,
    Applied,
    Waiting,
    Interviewing,
    OfferReceived,
    Accepted,
    Rejected,
    Withdrawn,
}
impl ApplicationStatus {
    /// Terminal states close the active follow-up; archiving stays independent of the status.
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Accepted | Self::Rejected | Self::Withdrawn)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Saved => "saved",
            Self::Applied => "applied",
            Self::Waiting => "waiting",
            Self::Interviewing => "interviewing",
            Self::OfferReceived => "offer_received",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Withdrawn => "withdrawn",
        }
    }
}
impl fmt::Display for ApplicationStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
impl FromStr for ApplicationStatus {
    type Err = ValidationError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "saved" => Ok(Self::Saved),
            "applied" => Ok(Self::Applied),
            "waiting" => Ok(Self::Waiting),
            "interviewing" => Ok(Self::Interviewing),
            "offer_received" => Ok(Self::OfferReceived),
            "accepted" => Ok(Self::Accepted),
            "rejected" => Ok(Self::Rejected),
            "withdrawn" => Ok(Self::Withdrawn),
            _ => Err(ValidationError::new("status", "Statut inconnu")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplicationDraft {
    company_id: EntityId,
    category_id: EntityId,
    title: Name,
    status: ApplicationStatus,
    applied_date: Option<CivilDate>,
    fields: ApplicationFields,
}
impl ApplicationDraft {
    pub fn new(
        company_id: EntityId,
        category_id: EntityId,
        title: &str,
    ) -> Result<Self, ValidationError> {
        Ok(Self {
            company_id,
            category_id,
            title: Name::new(title)
                .map_err(|error| ValidationError::new("title", error.message()))?,
            status: ApplicationStatus::Saved,
            applied_date: None,
            fields: ApplicationFields::default(),
        })
    }
    /// Corrections are allowed in either direction; a sent state needs a civil date.
    pub fn with_status(
        mut self,
        status: ApplicationStatus,
        date: Option<CivilDate>,
    ) -> Result<Self, ValidationError> {
        if !matches!(
            status,
            ApplicationStatus::Saved | ApplicationStatus::Withdrawn
        ) && date.is_none()
        {
            return Err(ValidationError::new(
                "applied_date",
                "La date de candidature est obligatoire dès l'envoi",
            ));
        }
        self.status = status;
        self.applied_date = date;
        Ok(self)
    }
    pub fn company_id(&self) -> EntityId {
        self.company_id
    }
    pub fn with_fields(mut self, fields: ApplicationFields) -> Result<Self, ValidationError> {
        self.fields = fields.validated()?;
        Ok(self)
    }
    pub fn fields(&self) -> &ApplicationFields {
        &self.fields
    }
    pub fn category_id(&self) -> EntityId {
        self.category_id
    }
    pub fn title(&self) -> &Name {
        &self.title
    }
    pub fn status(&self) -> ApplicationStatus {
        self.status
    }
    pub fn applied_date(&self) -> Option<CivilDate> {
        self.applied_date
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Application {
    id: EntityId,
    draft: ApplicationDraft,
    created_at: UtcInstant,
    updated_at: UtcInstant,
}
impl Application {
    pub fn new(
        id: EntityId,
        draft: ApplicationDraft,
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
            draft,
            created_at,
            updated_at,
        })
    }
    pub fn id(&self) -> EntityId {
        self.id
    }
    pub fn draft(&self) -> &ApplicationDraft {
        &self.draft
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
    fn sent_states_need_a_date_and_corrections_remain_possible() -> Result<(), ValidationError> {
        let draft = ApplicationDraft::new(
            EntityId::generate(),
            EntityId::generate(),
            "Développeur synthétique",
        )?;
        assert!(
            draft
                .clone()
                .with_status(ApplicationStatus::Applied, None)
                .is_err()
        );
        assert!("to_follow_up".parse::<ApplicationStatus>().is_err());
        assert!(ApplicationStatus::Accepted.is_terminal());
        assert!(ApplicationStatus::Rejected.is_terminal());
        assert!(ApplicationStatus::Withdrawn.is_terminal());
        assert!(!ApplicationStatus::Interviewing.is_terminal());
        assert!(!ApplicationStatus::Saved.is_terminal());
        assert_eq!(
            draft
                .clone()
                .with_status(ApplicationStatus::Withdrawn, None)?
                .applied_date(),
            None
        );
        let sent = draft.with_status(ApplicationStatus::Rejected, Some("2026-12-01".parse()?))?;
        assert_eq!(
            sent.with_status(ApplicationStatus::Saved, None)?.status(),
            ApplicationStatus::Saved
        );
        Ok(())
    }
}
