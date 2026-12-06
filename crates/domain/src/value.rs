use chrono::{DateTime, Datelike, NaiveDate, SecondsFormat, Utc};
use std::{fmt, str::FromStr};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{field} : {message}")]
pub struct ValidationError {
    field: &'static str,
    message: &'static str,
}
impl ValidationError {
    pub fn new(field: &'static str, message: &'static str) -> Self {
        Self { field, message }
    }
    pub fn field(&self) -> &'static str {
        self.field
    }
    pub fn message(&self) -> &'static str {
        self.message
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntityId(uuid::Uuid);
impl EntityId {
    pub fn generate() -> Self {
        Self(uuid::Uuid::new_v4())
    }
}
impl FromStr for EntityId {
    type Err = ValidationError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let id = uuid::Uuid::parse_str(value)
            .map_err(|_| ValidationError::new("id", "UUID invalide"))?;
        if id.is_nil() {
            return Err(ValidationError::new("id", "UUID vide interdit"));
        }
        Ok(Self(id))
    }
}
impl fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name(String);
impl Name {
    pub fn new(value: &str) -> Result<Self, ValidationError> {
        let value = value.trim();
        if value.is_empty() || value.chars().count() > 200 || value.chars().any(char::is_control) {
            return Err(ValidationError::new(
                "name",
                "Saisir entre 1 et 200 caractères, sans caractère de contrôle",
            ));
        }
        Ok(Self(value.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn normalized(&self) -> String {
        normalize_name(&self.0)
    }
}
/// Explicit normalization: collapse Unicode whitespace and lowercase, preserving accents.
pub fn normalize_name(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CivilDate(NaiveDate);
impl FromStr for CivilDate {
    type Err = ValidationError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let invalid = || ValidationError::new("date", "Date civile attendue au format AAAA-MM-JJ");
        let date = NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| invalid())?;
        if !(1..=9999).contains(&date.year()) || date.to_string() != value {
            return Err(invalid());
        }
        Ok(Self(date))
    }
}
impl fmt::Display for CivilDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UtcInstant(DateTime<Utc>);
impl UtcInstant {
    pub fn from_millis(value: i64) -> Result<Self, ValidationError> {
        let invalid = || ValidationError::new("instant", "Instant hors limites");
        let date = DateTime::from_timestamp_millis(value).ok_or_else(invalid)?;
        if !(1..=9999).contains(&date.year()) {
            return Err(invalid());
        }
        Ok(Self(date))
    }
    pub fn to_millis(self) -> i64 {
        self.0.timestamp_millis()
    }
}
impl FromStr for UtcInstant {
    type Err = ValidationError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let date = DateTime::parse_from_rfc3339(value)
            .map_err(|_| ValidationError::new("instant", "Instant UTC invalide"))?;
        let instant = Self::from_millis(date.timestamp_millis())?;
        if instant.to_string() != value {
            return Err(ValidationError::new(
                "instant",
                "Format UTC canonique avec millisecondes et Z attendu",
            ));
        }
        Ok(instant)
    }
}
impl fmt::Display for UtcInstant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.to_rfc3339_opts(SecondsFormat::Millis, true))
    }
}

/// HTTP(S) URL without embedded credentials; shared by offer and LinkedIn links.
pub fn validate_web_url(field: &'static str, value: &str) -> Result<String, ValidationError> {
    let url = url::Url::parse(value.trim())
        .map_err(|_| ValidationError::new(field, "URL HTTP ou HTTPS attendue"))?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(ValidationError::new(
            field,
            "URL HTTP ou HTTPS sans identifiants attendue",
        ));
    }
    Ok(url.into())
}

pub fn validate_offer_url(value: &str) -> Result<String, ValidationError> {
    validate_web_url("offer_url", value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_and_instants_are_distinct_and_canonical() -> Result<(), ValidationError> {
        assert_eq!("2024-02-29".parse::<CivilDate>()?.to_string(), "2024-02-29");
        for value in [
            "2025-02-29",
            "2026-2-03",
            "2026-01-01T00:00:00Z",
            "0000-01-01",
        ] {
            assert!(value.parse::<CivilDate>().is_err());
        }
        let instant = "2026-12-06T12:00:00.000Z".parse::<UtcInstant>()?;
        assert_eq!(instant.to_string(), "2026-12-06T12:00:00.000Z");
        for value in [
            "2026-12-06",
            "2026-12-06T13:00:00.000+01:00",
            "2026-12-06T12:00:00Z",
        ] {
            assert!(value.parse::<UtcInstant>().is_err());
        }
        assert!(UtcInstant::from_millis(i64::MAX).is_err());
        Ok(())
    }
    #[test]
    fn names_ids_and_urls_are_validated_without_external_access() -> Result<(), ValidationError> {
        assert_eq!(Name::new("  Équipe   TECH  ")?.normalized(), "équipe tech");
        assert!(Name::new(" \t").is_err());
        assert!(Name::new("hello\nworld").is_err());
        assert!(Name::new(&"a".repeat(201)).is_err());
        let id = EntityId::generate();
        assert_eq!(id.to_string().parse::<EntityId>()?, id);
        assert!(
            "00000000-0000-0000-0000-000000000000"
                .parse::<EntityId>()
                .is_err()
        );
        assert!("invalid".parse::<EntityId>().is_err());
        assert_eq!(
            validate_offer_url("HTTPS://EXAMPLE.INVALID/jobs")?,
            "https://example.invalid/jobs"
        );
        for value in [
            "file:///tmp/test",
            "javascript:alert(1)",
            "https://user:pass@example.invalid",
            "missing",
        ] {
            assert!(validate_offer_url(value).is_err());
        }
        Ok(())
    }
}
