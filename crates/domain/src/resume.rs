//! Resume library: resumes and their immutable versions. Paths are generated, never taken from user input.
use crate::{EntityId, UtcInstant, ValidationError};
use std::fmt;

/// Import allowlist; anything else is refused before any file access.
pub const ALLOWED_RESUME_EXTENSIONS: &[&str] = &["pdf", "docx", "odt"];
/// Upper bound for a single imported file; the setting stays configurable in code.
pub const MAX_RESUME_BYTES: u64 = 25 * 1024 * 1024;

/// Lowercased extension when it is in the allowlist.
pub fn resume_extension(file_name: &str) -> Option<&'static str> {
    let name = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let extension = name.rsplit('.').next()?;
    if extension.len() == name.len() {
        return None;
    }
    let extension = extension.to_ascii_lowercase();
    ALLOWED_RESUME_EXTENSIONS
        .iter()
        .find(|allowed| **allowed == extension)
        .copied()
}

/// Server-generated relative path; a UUID and an allowlisted extension cannot traverse.
pub fn build_relative_path(resume_id: EntityId, version_number: u32, extension: &str) -> String {
    format!("resumes/{resume_id}/v{version_number}.{extension}")
}

/// Mirrors the database CHECK: no traversal, no separators, no drive.
pub fn is_valid_relative_path(path: &str) -> bool {
    path.starts_with("resumes/")
        && !path.contains("..")
        && !path.contains('\\')
        && !path.contains(':')
        && !path.contains("//")
}

fn invalid(field: &'static str, message: &'static str) -> ValidationError {
    ValidationError::new(field, message)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumeDraft {
    pub name: String,
    pub category_id: Option<EntityId>,
    pub language: String,
}
impl ResumeDraft {
    pub fn validated(mut self) -> Result<Self, ValidationError> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() || self.name.len() > 200 {
            return Err(invalid(
                "name",
                "Le nom du CV est obligatoire (200 caractères maximum)",
            ));
        }
        self.language = self.language.trim().to_owned();
        if self.language.len() < 2
            || self.language.len() > 16
            || !self
                .language
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err(invalid("language", "Langue attendue (ex. fr, en, de-DE)"));
        }
        Ok(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    id: EntityId,
    name: String,
    category_id: Option<EntityId>,
    language: String,
    archived_at: Option<UtcInstant>,
    created_at: UtcInstant,
    updated_at: UtcInstant,
}
impl Resume {
    pub fn new(
        id: EntityId,
        draft: ResumeDraft,
        archived_at: Option<UtcInstant>,
        created_at: UtcInstant,
        updated_at: UtcInstant,
    ) -> Result<Self, ValidationError> {
        if updated_at < created_at {
            return Err(invalid("updated_at", "La modification précède la création"));
        }
        let draft = draft.validated()?;
        Ok(Self {
            id,
            name: draft.name,
            category_id: draft.category_id,
            language: draft.language,
            archived_at,
            created_at,
            updated_at,
        })
    }
    pub fn id(&self) -> EntityId {
        self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn category_id(&self) -> Option<EntityId> {
        self.category_id
    }
    pub fn language(&self) -> &str {
        &self.language
    }
    pub fn is_archived(&self) -> bool {
        self.archived_at.is_some()
    }
    pub fn archived_at(&self) -> Option<UtcInstant> {
        self.archived_at
    }
    pub fn created_at(&self) -> UtcInstant {
        self.created_at
    }
    pub fn updated_at(&self) -> UtcInstant {
        self.updated_at
    }
}

/// One immutable stored file; `relative_path` is always application-generated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumeVersion {
    id: EntityId,
    resume_id: EntityId,
    version_number: u32,
    relative_path: String,
    original_name: String,
    sha256: String,
    size_bytes: u64,
    created_at: UtcInstant,
}
impl ResumeVersion {
    pub fn new(
        id: EntityId,
        resume_id: EntityId,
        version_number: u32,
        relative_path: String,
        original_name: String,
        sha256: String,
        size_bytes: u64,
        created_at: UtcInstant,
    ) -> Result<Self, ValidationError> {
        if version_number == 0 {
            return Err(invalid(
                "version_number",
                "Le numéro de version commence à 1",
            ));
        }
        if !is_valid_relative_path(&relative_path) {
            return Err(invalid(
                "relative_path",
                "Chemin relatif invalide ou tentative de traversée",
            ));
        }
        let original_name = original_name.trim().to_owned();
        if original_name.is_empty() || original_name.len() > 255 {
            return Err(invalid("original_name", "Nom de fichier original invalide"));
        }
        if sha256.len() != 64
            || !sha256
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        {
            return Err(invalid("sha256", "Empreinte SHA-256 hexadécimale attendue"));
        }
        if size_bytes == 0 {
            return Err(invalid("size_bytes", "Le fichier importé est vide"));
        }
        Ok(Self {
            id,
            resume_id,
            version_number,
            relative_path,
            original_name,
            sha256,
            size_bytes,
            created_at,
        })
    }
    pub fn id(&self) -> EntityId {
        self.id
    }
    pub fn resume_id(&self) -> EntityId {
        self.resume_id
    }
    pub fn version_number(&self) -> u32 {
        self.version_number
    }
    pub fn relative_path(&self) -> &str {
        &self.relative_path
    }
    pub fn original_name(&self) -> &str {
        &self.original_name
    }
    pub fn sha256(&self) -> &str {
        &self.sha256
    }
    pub fn size_bytes(&self) -> u64 {
        self.size_bytes
    }
    pub fn created_at(&self) -> UtcInstant {
        self.created_at
    }
}
impl fmt::Display for ResumeVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v{} ({})", self.version_number, self.original_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extension_allowlist_and_path_rules() {
        assert_eq!(resume_extension("CV.pdf"), Some("pdf"));
        assert_eq!(
            resume_extension("C:\\Users\\x\\CV Final.DOCX"),
            Some("docx")
        );
        assert_eq!(resume_extension("notes.txt"), None);
        assert_eq!(resume_extension("noext"), None);
        let id = EntityId::generate();
        let path = build_relative_path(id, 3, "pdf");
        assert_eq!(path, format!("resumes/{id}/v3.pdf"));
        assert!(is_valid_relative_path(&path));
        assert!(!is_valid_relative_path("resumes/../data/x"));
        assert!(!is_valid_relative_path("resumes/..\\x"));
        assert!(!is_valid_relative_path("C:/x"));
        let at: UtcInstant = "2026-12-06T12:00:00.000Z".parse().unwrap();
        let version = ResumeVersion::new(
            EntityId::generate(),
            id,
            1,
            path,
            "cv.pdf".into(),
            "a".repeat(64),
            10,
            at,
        )
        .unwrap();
        assert_eq!(version.version_number(), 1);
        assert!(
            ResumeVersion::new(
                EntityId::generate(),
                id,
                1,
                "resumes/../evil.pdf".into(),
                "cv.pdf".into(),
                "a".repeat(64),
                10,
                at,
            )
            .is_err()
        );
        assert!(
            ResumeVersion::new(
                EntityId::generate(),
                id,
                1,
                build_relative_path(id, 1, "pdf"),
                "cv.pdf".into(),
                "A".repeat(64),
                10,
                at,
            )
            .is_err()
        );
    }
    #[test]
    fn draft_validates_name_and_language() {
        let draft = ResumeDraft {
            name: "  CV Full Stack ".into(),
            category_id: None,
            language: "fr".into(),
        }
        .validated()
        .unwrap();
        assert_eq!(draft.name, "CV Full Stack");
        let mut bad = draft.clone();
        bad.name = "  ".into();
        assert!(bad.validated().is_err());
        let mut bad = draft.clone();
        bad.language = "f".into();
        assert!(bad.validated().is_err());
    }
}
