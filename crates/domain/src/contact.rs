use crate::{EntityId, UtcInstant, ValidationError, validate_web_url};

/// Editable contact fields; at least one of first/last name is required.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContactDraft {
    pub first_name: String,
    pub last_name: String,
    pub company_id: Option<EntityId>,
    pub job_title: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub linkedin_url: Option<String>,
    pub role: Option<String>,
    pub notes: String,
}
fn optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}
fn validate_email(value: &str) -> Result<String, ValidationError> {
    let email = value.trim();
    if email.is_empty()
        || !email.contains('@')
        || email.contains(char::is_whitespace)
        || email.starts_with('@')
        || !email
            .rsplit('@')
            .next()
            .is_some_and(|domain| domain.contains('.'))
    {
        return Err(ValidationError::new("email", "Adresse e-mail invalide"));
    }
    Ok(email.to_owned())
}
impl ContactDraft {
    pub fn new(first_name: &str, last_name: &str) -> Result<Self, ValidationError> {
        let draft = Self {
            first_name: first_name.trim().to_owned(),
            last_name: last_name.trim().to_owned(),
            ..Default::default()
        };
        if draft.first_name.is_empty() && draft.last_name.is_empty() {
            return Err(ValidationError::new(
                "name",
                "Le nom ou le prénom est obligatoire",
            ));
        }
        Ok(draft)
    }
    pub fn validated(mut self) -> Result<Self, ValidationError> {
        if self.first_name.trim().is_empty() && self.last_name.trim().is_empty() {
            return Err(ValidationError::new(
                "name",
                "Le nom ou le prénom est obligatoire",
            ));
        }
        self.first_name = self.first_name.trim().to_owned();
        self.last_name = self.last_name.trim().to_owned();
        self.job_title = optional(self.job_title);
        self.phone = optional(self.phone);
        self.email = self.email.map(|value| validate_email(&value)).transpose()?;
        self.linkedin_url = self
            .linkedin_url
            .map(|value| validate_web_url("linkedin_url", &value))
            .transpose()?;
        self.role = optional(self.role);
        self.notes = self.notes.trim_end().to_owned();
        Ok(self)
    }
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
            .trim()
            .to_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    id: EntityId,
    draft: ContactDraft,
    created_at: UtcInstant,
    updated_at: UtcInstant,
}
impl Contact {
    pub fn new(
        id: EntityId,
        draft: ContactDraft,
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
            draft: draft.validated()?,
            created_at,
            updated_at,
        })
    }
    pub fn id(&self) -> EntityId {
        self.id
    }
    pub fn draft(&self) -> &ContactDraft {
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
    fn names_email_and_linkedin_are_validated() {
        assert!(ContactDraft::new("  ", "").is_err());
        let mut draft = ContactDraft::new("Camille", "Martin").unwrap();
        draft.email = Some("camille@example.invalid".into());
        draft.linkedin_url = Some("https://www.linkedin.com/in/camille".into());
        let draft = draft.validated().unwrap();
        assert_eq!(draft.full_name(), "Camille Martin");
        let mut draft = ContactDraft::new("A", "B").unwrap();
        draft.email = Some("pas-une-adresse".into());
        assert!(matches!(draft.validated(), Err(error) if error.field() == "email"));
        let mut draft = ContactDraft::new("A", "B").unwrap();
        draft.linkedin_url = Some("ftp://example.invalid".into());
        assert!(draft.validated().is_err());
        let contact = Contact::new(
            EntityId::generate(),
            ContactDraft::new("Lou", "Petit").unwrap(),
            "2026-12-06T12:00:00.000Z".parse().unwrap(),
            "2026-12-06T12:00:00.000Z".parse().unwrap(),
        )
        .unwrap();
        assert_eq!(contact.draft().last_name, "Petit");
    }
}
