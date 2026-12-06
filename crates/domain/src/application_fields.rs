use crate::{CivilDate, EntityId, ValidationError, validate_offer_url};
use std::str::FromStr;

macro_rules! choice {
    ($name:ident, $default:ident, $field:literal, {$($variant:ident => $value:literal),+ $(,)?}) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant),+ }
        impl Default for $name { fn default() -> Self { Self::$default } }
        impl $name { pub fn as_str(self) -> &'static str { match self { $(Self::$variant => $value),+ } } }
        impl FromStr for $name {
            type Err = ValidationError;
            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value { $($value => Ok(Self::$variant)),+, _ => Err(ValidationError::new($field, "Valeur inconnue")) }
            }
        }
    };
}
choice!(ContractType, Other, "contract_type", {
    Permanent => "permanent", FixedTerm => "fixed_term", Vie => "vie",
    Internship => "internship", Apprenticeship => "apprenticeship", Temporary => "temporary",
    Freelance => "freelance", TryAndHire => "try_and_hire", Other => "other"
});
choice!(RemoteType, Onsite, "remote_type", { Onsite => "onsite", Hybrid => "hybrid", Remote => "remote" });

/// Input values; validated before being attached to an application draft.
/// Monetary amounts are exact integers in the currency's minor unit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplicationFields {
    pub offer_url: Option<String>,
    pub description: String,
    pub resume_version_id: Option<EntityId>,
    pub country: Option<String>,
    pub city: Option<String>,
    pub start_date: Option<CivilDate>,
    pub contract_type: ContractType,
    pub source: Option<String>,
    pub salary_min: Option<i64>,
    pub salary_max: Option<i64>,
    pub currency: Option<String>,
    pub remote_type: Option<RemoteType>,
    pub interest: Option<u8>,
    pub notes: String,
}

impl ApplicationFields {
    pub(crate) fn validated(mut self) -> Result<Self, ValidationError> {
        self.offer_url = optional(self.offer_url)
            .map(|url| validate_offer_url(&url))
            .transpose()?;
        self.country = optional(self.country).map(|code| code.to_ascii_uppercase());
        if self
            .country
            .as_ref()
            .is_some_and(|code| !COUNTRIES.split_whitespace().any(|item| item == code))
        {
            return Err(ValidationError::new(
                "country",
                "Code pays ISO à deux lettres attendu, par exemple FR ou CH",
            ));
        }
        self.city = optional(self.city);
        self.source = optional(self.source);
        self.currency = optional(self.currency).map(|code| code.to_ascii_uppercase());
        if self.currency.as_ref().is_some_and(|code| {
            code.len() != 3 || !code.bytes().all(|byte| byte.is_ascii_uppercase())
        }) {
            return Err(ValidationError::new(
                "currency",
                "Code devise à trois lettres attendu, par exemple EUR ou CHF",
            ));
        }
        if self.salary_min.is_some_and(|amount| amount < 0)
            || self.salary_max.is_some_and(|amount| amount < 0)
        {
            return Err(ValidationError::new(
                "salary",
                "Le salaire ne peut pas être négatif",
            ));
        }
        if let (Some(min), Some(max)) = (self.salary_min, self.salary_max) {
            if min > max {
                return Err(ValidationError::new(
                    "salary",
                    "Le salaire minimum dépasse le maximum",
                ));
            }
        }
        if (self.salary_min.is_some() || self.salary_max.is_some()) && self.currency.is_none() {
            return Err(ValidationError::new(
                "currency",
                "Indiquez la devise du salaire",
            ));
        }
        if self.interest.is_some_and(|value| !(1..=5).contains(&value)) {
            return Err(ValidationError::new(
                "interest",
                "L’intérêt doit être compris entre 1 et 5",
            ));
        }
        Ok(self)
    }
}
fn optional(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_owned())
    })
}

/// Decimal input for the supported two-decimal salary currencies; no floating point.
pub fn parse_salary(value: &str) -> Result<Option<i64>, ValidationError> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let invalid = || {
        ValidationError::new(
            "salary",
            "Montant positif attendu, avec au plus deux décimales (ex. 45000,50)",
        )
    };
    let mut parts = value.split(['.', ',']);
    let whole = parts.next().ok_or_else(invalid)?;
    let fraction = parts.next().unwrap_or("");
    if whole.is_empty()
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        || parts.next().is_some()
    {
        return Err(invalid());
    }
    let whole: i64 = whole.parse().map_err(|_| invalid())?;
    let fraction: i64 = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<i64>().map_err(|_| invalid())? * if fraction.len() == 1 { 10 } else { 1 }
    };
    whole
        .checked_mul(100)
        .and_then(|amount| amount.checked_add(fraction))
        .map(Some)
        .ok_or_else(invalid)
}
pub fn format_salary(value: Option<i64>) -> String {
    value
        .map(|amount| format!("{},{:02}", amount / 100, amount % 100))
        .unwrap_or_default()
}
// ISO 3166-1 alpha-2 assigned codes; country names belong to the presentation layer.
const COUNTRIES: &str = "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW";

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn salary_decimal_conversion_is_exact_and_checked() -> Result<(), ValidationError> {
        for (text, amount) in [
            ("0", 0),
            ("45000,50", 4500050),
            ("12.3", 1230),
            ("92233720368547758.07", i64::MAX),
        ] {
            assert_eq!(parse_salary(text)?, Some(amount));
            assert_eq!(parse_salary(&format_salary(Some(amount)))?, Some(amount));
        }
        assert_eq!(parse_salary(" ")?, None);
        for text in [
            "-1",
            "1.001",
            "1e3",
            "1,2.3",
            "92233720368547758.08",
            "9223372036854775808",
        ] {
            assert!(parse_salary(text).is_err());
        }
        Ok(())
    }
    #[test]
    fn optional_fields_protect_salary_and_normalize_urls() -> Result<(), ValidationError> {
        let fields = ApplicationFields {
            offer_url: Some(" HTTPS://EXAMPLE.INVALID/jobs ".into()),
            country: Some("ch".into()),
            salary_min: Some(0),
            salary_max: Some(i64::MAX),
            currency: Some("chf".into()),
            interest: Some(5),
            ..Default::default()
        }
        .validated()?;
        assert_eq!(
            fields.offer_url.as_deref(),
            Some("https://example.invalid/jobs")
        );
        assert_eq!(fields.country.as_deref(), Some("CH"));
        for invalid in [
            ApplicationFields {
                salary_min: Some(-1),
                ..Default::default()
            },
            ApplicationFields {
                salary_min: Some(200),
                salary_max: Some(100),
                currency: Some("EUR".into()),
                ..Default::default()
            },
            ApplicationFields {
                salary_max: Some(0),
                ..Default::default()
            },
            ApplicationFields {
                country: Some("ZZ".into()),
                ..Default::default()
            },
            ApplicationFields {
                interest: Some(0),
                ..Default::default()
            },
            ApplicationFields {
                interest: Some(6),
                ..Default::default()
            },
            ApplicationFields {
                offer_url: Some("file:///local".into()),
                ..Default::default()
            },
        ] {
            assert!(invalid.validated().is_err());
        }
        Ok(())
    }
}
