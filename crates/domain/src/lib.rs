//! Domain values and rules, independent of persistence, GPUI and Windows.
mod application;
mod value;
pub use application::{Application, ApplicationDraft, ApplicationStatus};
pub use value::{
    CivilDate, EntityId, Name, UtcInstant, ValidationError, normalize_name, validate_offer_url,
};
