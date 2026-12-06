use crate::{CatalogRepository, Category, Clock, Company, RepositoryError, ServiceError};
use career_domain::{EntityId, Name, UtcInstant, ValidationError, validate_offer_url};
use std::future::Future;

#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct Catalog {
    pub companies: Vec<Company>,
    pub categories: Vec<Category>,
}

#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct CompanyInput {
    pub name: String,
    pub website: String,
    pub careers_url: String,
    pub sector: String,
    pub country: String,
    pub notes: String,
}
impl CompanyInput {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }
}
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct CategoryInput {
    pub name: String,
    pub color: String,
}
impl CategoryInput {
    pub fn new(name: impl Into<String>, color: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            color: color.into(),
        }
    }
}

pub trait CatalogAdministration: CatalogRepository {
    fn catalog(&self) -> impl Future<Output = Result<Catalog, RepositoryError>> + Send;
    fn company(
        &self,
        id: EntityId,
    ) -> impl Future<Output = Result<Option<Company>, RepositoryError>> + Send;
    fn category(
        &self,
        id: EntityId,
    ) -> impl Future<Output = Result<Option<Category>, RepositoryError>> + Send;
    fn update_company(
        &self,
        company: &Company,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn delete_company(
        &self,
        id: EntityId,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn archive_company(
        &self,
        id: EntityId,
        archived: bool,
        at: UtcInstant,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn save_category(
        &self,
        category: &Category,
        at: UtcInstant,
        is_new: bool,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn delete_category(
        &self,
        id: EntityId,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn archive_category(
        &self,
        id: EntityId,
        archived: bool,
        at: UtcInstant,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}

fn optional(value: String) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}
fn optional_url(value: String, field: &'static str) -> Result<Option<String>, ValidationError> {
    optional(value)
        .map(|value| {
            validate_offer_url(&value).map_err(|_| {
                ValidationError::new(field, "URL HTTP ou HTTPS sans identifiants attendue")
            })
        })
        .transpose()
}

pub struct CatalogService<R, C> {
    repository: R,
    clock: C,
}
impl<R: CatalogAdministration, C: Clock> CatalogService<R, C> {
    pub fn new(repository: R, clock: C) -> Self {
        Self { repository, clock }
    }
    pub async fn save_company(
        &self,
        id: Option<EntityId>,
        input: CompanyInput,
    ) -> Result<Company, ServiceError> {
        let name = Name::new(&input.name)?;
        let website = optional_url(input.website, "website")?;
        let careers_url = optional_url(input.careers_url, "careers_url")?;
        let country = optional(input.country).map(|value| value.to_ascii_uppercase());
        if country.as_ref().is_some_and(|value| {
            value.len() != 2 || !value.bytes().all(|byte| byte.is_ascii_uppercase())
        }) {
            return Err(ValidationError::new(
                "country",
                "Code pays à deux lettres attendu, par exemple FR ou CH",
            )
            .into());
        }
        let now = self.clock.now()?;
        let is_new = id.is_none();
        let mut company = match id {
            Some(id) => self
                .repository
                .company(id)
                .await?
                .ok_or(RepositoryError::NotFound)?,
            None => Company::new(EntityId::generate(), name.clone(), now),
        };
        company.name = name;
        company.website = website;
        company.careers_url = careers_url;
        company.sector = optional(input.sector);
        company.country = country;
        company.notes = input.notes;
        company.updated_at = now;
        if is_new {
            self.repository.insert_company(&company).await?;
        } else {
            self.repository.update_company(&company).await?;
        }
        Ok(company)
    }
    pub async fn save_category(
        &self,
        id: Option<EntityId>,
        input: CategoryInput,
    ) -> Result<Category, ServiceError> {
        let name = Name::new(&input.name)?;
        if name.as_str().chars().count() > 100 {
            return Err(ValidationError::new(
                "name",
                "Le nom de catégorie est limité à 100 caractères",
            )
            .into());
        }
        let color = input.color.trim();
        if color.len() != 7
            || !color.starts_with('#')
            || !color.bytes().skip(1).all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(ValidationError::new("color", "Couleur au format #RRGGBB attendue").into());
        }
        let mut category = Category::new(
            id.unwrap_or_else(EntityId::generate),
            name.as_str().to_owned(),
            color.to_ascii_lowercase(),
        );
        if let Some(id) = id {
            category.archived_at = self
                .repository
                .category(id)
                .await?
                .ok_or(RepositoryError::NotFound)?
                .archived_at;
        }
        self.repository
            .save_category(&category, self.clock.now()?, id.is_none())
            .await?;
        Ok(category)
    }
    pub async fn delete_company(&self, id: EntityId) -> Result<(), ServiceError> {
        self.repository.delete_company(id).await?;
        Ok(())
    }
    pub async fn delete_category(&self, id: EntityId) -> Result<(), ServiceError> {
        self.repository.delete_category(id).await?;
        Ok(())
    }
    pub async fn archive_company(&self, id: EntityId, archived: bool) -> Result<(), ServiceError> {
        self.repository
            .archive_company(id, archived, self.clock.now()?)
            .await?;
        Ok(())
    }
    pub async fn archive_category(&self, id: EntityId, archived: bool) -> Result<(), ServiceError> {
        self.repository
            .archive_category(id, archived, self.clock.now()?)
            .await?;
        Ok(())
    }
}
