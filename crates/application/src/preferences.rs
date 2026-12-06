use crate::RepositoryError;
use std::future::Future;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
    #[default]
    System,
}
impl Appearance {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }
}
pub trait PreferencesRepository: Send + Sync {
    fn appearance(&self) -> impl Future<Output = Result<Appearance, RepositoryError>> + Send;
    fn set_appearance(
        &self,
        value: Appearance,
        at: career_domain::UtcInstant,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}
