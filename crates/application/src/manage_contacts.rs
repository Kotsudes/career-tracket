//! Contact use cases, N:M association ports and the bounded searchable list.
use crate::{Clock, RepositoryError, ServiceError};
use career_domain::{Contact, ContactDraft, EntityId, UtcInstant, normalize_name};
use std::future::Future;

pub const CONTACT_PAGE_SIZE: u32 = 25;

/// List row: the contact, its optional company, archive flag and association count.
#[derive(Clone, Debug)]
pub struct ContactRow {
    pub contact: Contact,
    pub company_name: Option<String>,
    pub archived: bool,
    pub applications: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContactQuery {
    pub search: String,
    pub show_archived: bool,
}
impl ContactQuery {
    pub fn is_default(&self) -> bool {
        self.search.trim().is_empty() && !self.show_archived
    }
}

#[derive(Clone, Debug)]
pub struct ContactPage {
    pub rows: Vec<ContactRow>,
    pub total: u32,
}

/// Filters and paginates fetched rows in Rust, Unicode-normalized like applications.
pub fn select_contacts(
    mut rows: Vec<ContactRow>,
    query: &ContactQuery,
    offset: u32,
) -> ContactPage {
    let search = normalize_name(query.search.trim());
    rows.retain(|row| {
        if !query.show_archived && row.archived {
            return false;
        }
        if search.is_empty() {
            return true;
        }
        let draft = row.contact.draft();
        let haystack = [
            draft.full_name(),
            row.company_name.clone().unwrap_or_default(),
            draft.job_title.clone().unwrap_or_default(),
            draft.role.clone().unwrap_or_default(),
            draft.email.clone().unwrap_or_default(),
        ];
        haystack
            .iter()
            .any(|part| normalize_name(part).contains(&search))
    });
    // Stable alphabetical order on the normalized full name, then company, then id.
    rows.sort_by(|a, b| {
        normalize_name(&a.contact.draft().full_name())
            .cmp(&normalize_name(&b.contact.draft().full_name()))
            .then_with(|| {
                normalize_name(a.company_name.as_deref().unwrap_or(""))
                    .cmp(&normalize_name(b.company_name.as_deref().unwrap_or("")))
            })
            .then_with(|| a.contact.id().to_string().cmp(&b.contact.id().to_string()))
    });
    let total = rows.len() as u32;
    let rows = rows
        .into_iter()
        .skip(offset as usize)
        .take(CONTACT_PAGE_SIZE as usize)
        .collect();
    ContactPage { rows, total }
}

pub trait ContactRepository: Send + Sync {
    fn insert_contact(
        &self,
        contact: &Contact,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn contact(
        &self,
        id: EntityId,
    ) -> impl Future<Output = Result<Option<Contact>, RepositoryError>> + Send;
}

pub trait ContactAdministration: ContactRepository {
    /// Atomic update; reject a stale snapshot like applications.
    fn update_contact(
        &self,
        before: &Contact,
        after: &Contact,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Deletes the contact; associations and events are detached by the schema, history kept.
    fn delete_contact(
        &self,
        id: EntityId,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn set_contact_archived(
        &self,
        id: EntityId,
        archived: bool,
        at: UtcInstant,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn contact_page(
        &self,
        query: &ContactQuery,
        offset: u32,
    ) -> impl Future<Output = Result<ContactPage, RepositoryError>> + Send;
    /// Non-blocking duplicate hint: same normalized name and company.
    fn contact_duplicates(
        &self,
        draft: &ContactDraft,
        except: Option<EntityId>,
    ) -> impl Future<Output = Result<Vec<ContactRow>, RepositoryError>> + Send;
    fn application_contacts(
        &self,
        application_id: EntityId,
    ) -> impl Future<Output = Result<Vec<ContactRow>, RepositoryError>> + Send;
    /// Idempotent association; both sides must exist.
    fn associate_contact(
        &self,
        application_id: EntityId,
        contact_id: EntityId,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Removing the association never deletes the contact or the application.
    fn dissociate_contact(
        &self,
        application_id: EntityId,
        contact_id: EntityId,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}

pub struct ContactService<R, C> {
    repository: R,
    clock: C,
}
impl<R: ContactRepository, C: Clock> ContactService<R, C> {
    pub fn new(repository: R, clock: C) -> Self {
        Self { repository, clock }
    }
    pub async fn create(&self, draft: ContactDraft) -> Result<Contact, ServiceError> {
        let now = self.clock.now()?;
        let contact = Contact::new(EntityId::generate(), draft, now, now)?;
        self.repository.insert_contact(&contact).await?;
        Ok(contact)
    }
}

pub struct ContactEditor<R, C> {
    repository: R,
    clock: C,
}
impl<R: ContactAdministration, C: Clock> ContactEditor<R, C> {
    pub fn new(repository: R, clock: C) -> Self {
        Self { repository, clock }
    }
    pub async fn update(
        &self,
        before: &Contact,
        draft: ContactDraft,
    ) -> Result<Contact, ServiceError> {
        let after = Contact::new(before.id(), draft, before.created_at(), self.clock.now()?)?;
        self.repository.update_contact(before, &after).await?;
        Ok(after)
    }
    pub async fn delete(&self, id: EntityId) -> Result<(), ServiceError> {
        self.repository.delete_contact(id).await?;
        Ok(())
    }
    pub async fn set_archived(&self, id: EntityId, archived: bool) -> Result<(), ServiceError> {
        self.repository
            .set_contact_archived(id, archived, self.clock.now()?)
            .await?;
        Ok(())
    }
    pub async fn associate(
        &self,
        application_id: EntityId,
        contact_id: EntityId,
    ) -> Result<(), ServiceError> {
        Ok(self
            .repository
            .associate_contact(application_id, contact_id)
            .await?)
    }
    pub async fn dissociate(
        &self,
        application_id: EntityId,
        contact_id: EntityId,
    ) -> Result<(), ServiceError> {
        Ok(self
            .repository
            .dissociate_contact(application_id, contact_id)
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use career_domain::Contact;

    fn row(first: &str, last: &str, company: Option<&str>, archived: bool) -> ContactRow {
        let id = EntityId::generate();
        let draft = ContactDraft::new(first, last).unwrap();
        let at: UtcInstant = "2026-12-06T12:00:00.000Z".parse().unwrap();
        ContactRow {
            contact: Contact::new(id, draft, at, at).unwrap(),
            company_name: company.map(str::to_owned),
            archived,
            applications: 0,
        }
    }

    #[test]
    fn search_matches_name_company_role_and_hides_archived() {
        let rows = vec![
            row("Camille", "Martin", Some("Qim info"), false),
            row("Alex", "Bernard", Some("Webnet"), false),
            row("Lou", "Petit", Some("Sogeti"), true),
        ];
        let page = select_contacts(
            rows.clone(),
            &ContactQuery {
                search: "  QIM ".into(),
                show_archived: false,
            },
            0,
        );
        assert_eq!(page.total, 1);
        assert_eq!(page.rows[0].contact.draft().last_name, "Martin");
        let page = select_contacts(
            rows.clone(),
            &ContactQuery {
                search: "bernard".into(),
                show_archived: false,
            },
            0,
        );
        assert_eq!(page.total, 1);
        // Archivé masqué par défaut, visible avec show_archived, tri alphabétique stable.
        let page = select_contacts(
            rows,
            &ContactQuery {
                show_archived: true,
                ..Default::default()
            },
            0,
        );
        assert_eq!(page.total, 3);
        let names: Vec<String> = page
            .rows
            .iter()
            .map(|row| row.contact.draft().full_name())
            .collect();
        assert_eq!(names, ["Alex Bernard", "Camille Martin", "Lou Petit"]);
    }
}
