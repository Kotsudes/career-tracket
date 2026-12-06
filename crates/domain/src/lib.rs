//! Domain values and rules, independent of persistence, GPUI and Windows.
mod application;
mod application_fields;
mod contact;
mod interview;
mod reminder;
mod resume;
mod value;
pub use application::{Application, ApplicationDraft, ApplicationStatus};
pub use application_fields::{
    ApplicationFields, ContractType, RemoteType, format_salary, parse_salary,
};
pub use contact::{Contact, ContactDraft};
pub use interview::{Interview, InterviewDraft, InterviewState, InterviewType};
pub use reminder::{
    OffsetUnit, Reminder, ReminderOrigin, ReminderRule, ReminderStatus, RuleEventType,
};
pub use resume::{
    ALLOWED_RESUME_EXTENSIONS, MAX_RESUME_BYTES, Resume, ResumeDraft, ResumeVersion,
    build_relative_path, is_valid_relative_path, resume_extension,
};
pub use value::{
    CivilDate, EntityId, Name, UtcInstant, ValidationError, normalize_name, validate_offer_url,
    validate_web_url,
};
