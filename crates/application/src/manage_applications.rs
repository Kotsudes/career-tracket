use crate::{ApplicationRepository, Clock, RepositoryError, ServiceError};
use career_domain::{
    Application, ApplicationDraft, ApplicationStatus, CivilDate, ContractType, EntityId,
    UtcInstant, normalize_name,
};
use std::future::Future;

pub const PAGE_SIZE: u32 = 25;

#[derive(Clone, Debug)]
pub struct ApplicationRow {
    pub application: Application,
    pub company_name: String,
    pub category_name: String,
    pub archived: bool,
}

/// One immutable status transition; `old_status` is None for the initial entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusHistoryEntry {
    pub changed_at: UtcInstant,
    pub old_status: Option<ApplicationStatus>,
    pub new_status: ApplicationStatus,
}

/// One entry of the append-only event log; the last interaction is derived from these rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventEntry {
    pub id: EntityId,
    pub application_id: EntityId,
    pub kind: String,
    pub occurred_at: UtcInstant,
    pub notes: String,
    pub application_title: String,
    pub company_name: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortColumn {
    #[default]
    Created,
    Company,
    Title,
    Contract,
    AppliedDate,
    Status,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortDirection {
    Asc,
    #[default]
    Desc,
}
impl SortDirection {
    pub fn toggled(self) -> Self {
        match self {
            Self::Asc => Self::Desc,
            Self::Desc => Self::Asc,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ApplicationSort {
    pub column: SortColumn,
    pub direction: SortDirection,
}

/// Combined, user-driven list query; every field is optional and AND-combined.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplicationQuery {
    pub search: String,
    pub category_id: Option<EntityId>,
    pub status: Option<ApplicationStatus>,
    pub contract: Option<ContractType>,
    pub country: Option<String>,
    pub applied_from: Option<CivilDate>,
    pub applied_to: Option<CivilDate>,
    pub show_archived: bool,
    pub sort: ApplicationSort,
}
impl ApplicationQuery {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug)]
pub struct ApplicationPage {
    pub rows: Vec<ApplicationRow>,
    pub total: u32,
    /// Non-archived, non-terminal rows among the filtered result.
    pub active: u32,
}

/// Filters, sorts and paginates already-fetched rows; Unicode-aware, no SQL string building.
pub fn select_applications(
    mut rows: Vec<ApplicationRow>,
    query: &ApplicationQuery,
    offset: u32,
) -> ApplicationPage {
    let search = normalize_name(query.search.trim());
    let country = query
        .country
        .as_ref()
        .map(|value| value.trim().to_uppercase())
        .filter(|value| !value.is_empty());
    rows.retain(|row| {
        let draft = row.application.draft();
        let fields = draft.fields();
        if !query.show_archived && row.archived {
            return false;
        }
        if let Some(category) = query.category_id {
            if draft.category_id() != category {
                return false;
            }
        }
        if let Some(status) = query.status {
            if draft.status() != status {
                return false;
            }
        }
        if let Some(contract) = query.contract {
            if fields.contract_type != contract {
                return false;
            }
        }
        if let Some(country) = &country {
            if fields.country.as_ref() != Some(country) {
                return false;
            }
        }
        if query.applied_from.is_some() || query.applied_to.is_some() {
            let Some(date) = draft.applied_date() else {
                return false;
            };
            if query.applied_from.is_some_and(|from| date < from) {
                return false;
            }
            if query.applied_to.is_some_and(|to| date > to) {
                return false;
            }
        }
        if !search.is_empty() {
            let company = normalize_name(&row.company_name);
            let title = normalize_name(draft.title().as_str());
            if !company.contains(&search) && !title.contains(&search) {
                return false;
            }
        }
        true
    });
    let id = |row: &ApplicationRow| row.application.id();
    let key = |row: &ApplicationRow| -> (
        String,
        String,
        String,
        Option<CivilDate>,
        &'static str,
        String,
    ) {
        let draft = row.application.draft();
        match query.sort.column {
            SortColumn::Created => (
                row.application.created_at().to_string(),
                id(row).to_string(),
                String::new(),
                None,
                "",
                String::new(),
            ),
            SortColumn::Company => (
                normalize_name(&row.company_name),
                normalize_name(draft.title().as_str()),
                String::new(),
                None,
                "",
                id(row).to_string(),
            ),
            SortColumn::Title => (
                normalize_name(draft.title().as_str()),
                normalize_name(&row.company_name),
                String::new(),
                None,
                "",
                id(row).to_string(),
            ),
            SortColumn::Contract => (
                draft.fields().contract_type.as_str().to_owned(),
                String::new(),
                String::new(),
                None,
                "",
                id(row).to_string(),
            ),
            SortColumn::AppliedDate => (
                String::new(),
                String::new(),
                String::new(),
                draft.applied_date(),
                "",
                id(row).to_string(),
            ),
            SortColumn::Status => (
                draft.status().as_str().to_owned(),
                String::new(),
                String::new(),
                None,
                "",
                id(row).to_string(),
            ),
        }
    };
    let descending = query.sort.direction == SortDirection::Desc;
    // Undated applications always stay at the end, whatever the direction.
    rows.sort_by(|a, b| {
        let (ka, kb) = (key(a), key(b));
        let ord = ka.cmp(&kb);
        match query.sort.column {
            SortColumn::AppliedDate => match (ka.3, kb.3) {
                (None, None) => ord.then_with(|| ka.5.cmp(&kb.5)),
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (Some(_), None) => std::cmp::Ordering::Less,
                (Some(_), Some(_)) if descending => ord.reverse(),
                (Some(_), Some(_)) => ord,
            },
            _ if descending => ord.reverse(),
            _ => ord,
        }
    });
    let total = rows.len() as u32;
    let active = rows
        .iter()
        .filter(|row| !row.archived && !row.application.draft().status().is_terminal())
        .count() as u32;
    let rows = rows
        .into_iter()
        .skip(offset as usize)
        .take(PAGE_SIZE as usize)
        .collect();
    ApplicationPage {
        rows,
        total,
        active,
    }
}

pub trait ApplicationAdministration: ApplicationRepository {
    /// Atomic update and status history; reject a stale snapshot.
    fn update_application(
        &self,
        before: &Application,
        after: &Application,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn delete_application(
        &self,
        id: EntityId,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn application_page(
        &self,
        query: &ApplicationQuery,
        offset: u32,
    ) -> impl Future<Output = Result<ApplicationPage, RepositoryError>> + Send;
    fn application_row(
        &self,
        id: EntityId,
    ) -> impl Future<Output = Result<Option<ApplicationRow>, RepositoryError>> + Send;
    fn application_history(
        &self,
        id: EntityId,
    ) -> impl Future<Output = Result<Vec<StatusHistoryEntry>, RepositoryError>> + Send;
    /// Archiving is independent of the status; a single UPDATE is atomic.
    fn set_application_archived(
        &self,
        id: EntityId,
        archived: bool,
        at: UtcInstant,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    fn application_duplicates(
        &self,
        draft: &ApplicationDraft,
        except: Option<EntityId>,
    ) -> impl Future<Output = Result<Vec<ApplicationRow>, RepositoryError>> + Send;
    /// Latest events across all applications, most recent first (timeline).
    fn recent_events(
        &self,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<EventEntry>, RepositoryError>> + Send;
    /// Derived last interaction of an application: most recent event instant, if any.
    fn last_interaction(
        &self,
        application_id: EntityId,
    ) -> impl Future<Output = Result<Option<UtcInstant>, RepositoryError>> + Send;
}
pub struct ApplicationEditor<R, C> {
    repository: R,
    clock: C,
}
impl<R: ApplicationAdministration, C: Clock> ApplicationEditor<R, C> {
    pub fn new(repository: R, clock: C) -> Self {
        Self { repository, clock }
    }
    pub async fn update(
        &self,
        before: &Application,
        draft: ApplicationDraft,
    ) -> Result<Application, ServiceError> {
        let after = Application::new(before.id(), draft, before.created_at(), self.clock.now()?)?;
        self.repository.update_application(before, &after).await?;
        Ok(after)
    }
    pub async fn delete(&self, id: EntityId) -> Result<(), ServiceError> {
        self.repository.delete_application(id).await?;
        Ok(())
    }
    pub async fn set_archived(&self, id: EntityId, archived: bool) -> Result<(), ServiceError> {
        self.repository
            .set_application_archived(id, archived, self.clock.now()?)
            .await?;
        Ok(())
    }
    pub async fn history(&self, id: EntityId) -> Result<Vec<StatusHistoryEntry>, ServiceError> {
        Ok(self.repository.application_history(id).await?)
    }
    pub async fn recent_events(&self, limit: u32) -> Result<Vec<EventEntry>, ServiceError> {
        Ok(self.repository.recent_events(limit).await?)
    }
    pub async fn last_interaction(
        &self,
        application_id: EntityId,
    ) -> Result<Option<UtcInstant>, ServiceError> {
        Ok(self.repository.last_interaction(application_id).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use career_domain::{ApplicationFields, RemoteType, UtcInstant};

    fn row(
        title: &str,
        company: &str,
        category: &str,
        status: ApplicationStatus,
        applied: Option<&str>,
        contract: ContractType,
        country: Option<&str>,
        created: &str,
    ) -> ApplicationRow {
        let id = EntityId::generate();
        let category_id: EntityId = category.parse().unwrap();
        let draft = ApplicationDraft::new(id, category_id, title)
            .unwrap()
            .with_status(status, applied.map(|value| value.parse().unwrap()))
            .unwrap()
            .with_fields(ApplicationFields {
                country: country.map(str::to_owned),
                contract_type: contract,
                remote_type: Some(RemoteType::Remote),
                ..Default::default()
            })
            .unwrap();
        let at: UtcInstant = created.parse().unwrap();
        ApplicationRow {
            application: Application::new(id, draft, at, at).unwrap(),
            company_name: company.to_owned(),
            category_name: "Catégorie".to_owned(),
            archived: false,
        }
    }

    fn sample() -> Vec<ApplicationRow> {
        let cat_a = "00000000-0000-4000-8000-0000000000a1";
        let cat_b = "00000000-0000-4000-8000-0000000000b2";
        vec![
            row(
                "Développeur Full Stack",
                "Qim info",
                cat_a,
                ApplicationStatus::Interviewing,
                Some("2026-12-02"),
                ContractType::Permanent,
                Some("CH"),
                "2026-12-02T10:00:00.000Z",
            ),
            row(
                "Développeur Java",
                "Amaris",
                cat_b,
                ApplicationStatus::Waiting,
                Some("2026-11-30"),
                ContractType::Vie,
                Some("FR"),
                "2026-11-30T09:00:00.000Z",
            ),
            row(
                "Automaticien de tests",
                "Sogeti",
                cat_a,
                ApplicationStatus::Saved,
                None,
                ContractType::Permanent,
                None,
                "2026-11-23T08:00:00.000Z",
            ),
        ]
    }

    #[test]
    fn search_matches_company_or_title_case_and_space_insensitively() {
        let rows = sample();
        let query = ApplicationQuery {
            search: "  QIM   INFO ".into(),
            ..Default::default()
        };
        let page = select_applications(rows.clone(), &query, 0);
        assert_eq!(page.total, 1);
        assert_eq!(page.rows[0].company_name, "Qim info");
        let query = ApplicationQuery {
            search: "java".into(),
            ..Default::default()
        };
        assert_eq!(select_applications(rows.clone(), &query, 0).total, 1);
        let query = ApplicationQuery {
            search: "inexistant".into(),
            ..Default::default()
        };
        assert_eq!(select_applications(rows, &query, 0).total, 0);
    }

    #[test]
    fn filters_combine_and_date_range_excludes_undated_rows() {
        let rows = sample();
        let cat_a: EntityId = "00000000-0000-4000-8000-0000000000a1".parse().unwrap();
        let query = ApplicationQuery {
            category_id: Some(cat_a),
            status: Some(ApplicationStatus::Saved),
            contract: Some(ContractType::Permanent),
            ..Default::default()
        };
        let page = select_applications(rows.clone(), &query, 0);
        assert_eq!(page.total, 1);
        assert_eq!(page.rows[0].company_name, "Sogeti");
        let query = ApplicationQuery {
            status: Some(ApplicationStatus::Waiting),
            country: Some("fr".into()),
            ..Default::default()
        };
        assert_eq!(select_applications(rows.clone(), &query, 0).total, 1);
        let query = ApplicationQuery {
            applied_from: Some("2026-12-01".parse().unwrap()),
            applied_to: Some("2026-12-31".parse().unwrap()),
            ..Default::default()
        };
        let page = select_applications(rows, &query, 0);
        assert_eq!(page.total, 1);
        assert_eq!(page.rows[0].company_name, "Qim info");
    }

    #[test]
    fn sorting_is_stable_and_respects_direction_with_undated_last() {
        let rows = sample();
        let query = ApplicationQuery {
            sort: ApplicationSort {
                column: SortColumn::Company,
                direction: SortDirection::Asc,
            },
            ..Default::default()
        };
        let page = select_applications(rows.clone(), &query, 0);
        let names: Vec<&str> = page.rows.iter().map(|r| r.company_name.as_str()).collect();
        assert_eq!(names, ["Amaris", "Qim info", "Sogeti"]);
        let query = ApplicationQuery {
            sort: ApplicationSort {
                column: SortColumn::AppliedDate,
                direction: SortDirection::Asc,
            },
            ..Default::default()
        };
        let page = select_applications(rows.clone(), &query, 0);
        assert_eq!(page.rows[0].company_name, "Amaris");
        assert_eq!(page.rows[1].company_name, "Qim info");
        assert_eq!(page.rows[2].company_name, "Sogeti"); // sans date, toujours en dernier
        let query = ApplicationQuery {
            sort: ApplicationSort {
                column: SortColumn::AppliedDate,
                direction: SortDirection::Desc,
            },
            ..Default::default()
        };
        let page = select_applications(rows, &query, 0);
        assert_eq!(page.rows[0].company_name, "Qim info");
        assert_eq!(page.rows[2].company_name, "Sogeti");
    }

    #[test]
    fn archived_rows_are_hidden_unless_requested_and_terminal_are_not_active() {
        let mut rows = sample();
        rows[2].archived = true; // Sogeti archivée
        let mut rejected = row(
            "Refusée",
            "Gamma",
            "00000000-0000-4000-8000-0000000000a1",
            ApplicationStatus::Rejected,
            Some("2026-12-05"),
            ContractType::Permanent,
            None,
            "2026-12-05T10:00:00.000Z",
        );
        rejected.archived = false;
        rows.push(rejected);
        let page = select_applications(rows.clone(), &ApplicationQuery::default(), 0);
        assert_eq!(page.total, 3);
        assert!(page.rows.iter().all(|row| !row.archived));
        // actives = non archivées et non terminales : Qim (interviewing) + Amaris (waiting)
        assert_eq!(page.active, 2);
        let page = select_applications(
            rows,
            &ApplicationQuery {
                show_archived: true,
                ..Default::default()
            },
            0,
        );
        assert_eq!(page.total, 4);
        assert_eq!(page.active, 2);
    }

    #[test]
    fn pagination_reports_total_and_slices() {
        let rows: Vec<ApplicationRow> = (0..30)
            .map(|i| {
                row(
                    &format!("Poste {i:02}"),
                    "Entreprise",
                    "00000000-0000-4000-8000-0000000000a1",
                    ApplicationStatus::Saved,
                    None,
                    ContractType::Other,
                    None,
                    &format!("2026-11-{:02}T08:00:00.000Z", i.min(28) + 1),
                )
            })
            .collect();
        let page = select_applications(rows.clone(), &ApplicationQuery::default(), 0);
        assert_eq!(page.total, 30);
        assert_eq!(page.rows.len(), 25);
        let page = select_applications(rows, &ApplicationQuery::default(), 25);
        assert_eq!(page.total, 30);
        assert_eq!(page.rows.len(), 5);
    }
}
