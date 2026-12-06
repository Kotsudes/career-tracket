use super::*;
use career_application::{
    Appearance, ApplicationRepository, ApplicationService, CatalogAdministration,
    CatalogRepository, CatalogService, CategoryInput, Clock, ClockError, CompanyInput,
    CompanyService, PreferencesRepository, RepositoryError, ServiceError,
};
use career_domain::{ApplicationDraft, ApplicationStatus, EntityId, UtcInstant};
type TestResult = Result<(), Box<dyn std::error::Error>>;
const NOW: &str = "2026-12-06T12:00:00.000Z";
const CATEGORY: &str = "00000000-0000-4000-8000-000000000001";

#[tokio::test]
async fn full_application_roundtrip_updates_history_and_rejects_stale_writes() -> TestResult {
    use career_application::{ApplicationAdministration, ApplicationEditor};
    use career_domain::{ApplicationFields, ContractType, RemoteType};
    let (_dir, paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let company = CompanyService::new(db.clone(), clock)
        .create("Entreprise synthétique")
        .await?;
    let resume = EntityId::generate();
    let version = EntityId::generate();
    sqlx::query("INSERT INTO resumes(id,name,language,created_at,updated_at) VALUES(?,'CV synthétique','fr',?,?)").bind(resume.to_string()).bind(NOW).bind(NOW).execute(&db.pool).await?;
    sqlx::query("INSERT INTO resume_versions(id,resume_id,version_number,relative_path,original_name,sha256,size_bytes,created_at) VALUES(?,?,1,'resumes/synthetic/v1.pdf','synthetic.pdf',?,10,?)")
        .bind(version.to_string()).bind(resume.to_string()).bind("a".repeat(64)).bind(NOW).execute(&db.pool).await?;
    let fields = ApplicationFields {
        offer_url: Some("HTTPS://EXAMPLE.INVALID/jobs#details".into()),
        description: "Offre synthétique\nDescription conservée".into(),
        country: Some("ch".into()),
        city: Some("Genève".into()),
        start_date: Some("2027-01-15".parse()?),
        contract_type: ContractType::Permanent,
        source: Some("Site carrière".into()),
        salary_min: Some(4500050),
        salary_max: Some(5500099),
        currency: Some("chf".into()),
        remote_type: Some(RemoteType::Hybrid),
        interest: Some(4),
        notes: "Notes synthétiques".into(),
        resume_version_id: Some(version),
    };
    let draft = ApplicationDraft::new(company.id, CATEGORY.parse()?, "Développeur synthétique")?
        .with_fields(fields)?;
    let initial = ApplicationService::new(db.clone(), clock)
        .create(draft.clone())
        .await?;
    assert_eq!(db.application(initial.id()).await?.as_ref(), Some(&initial));
    let duplicates = db
        .application_duplicates(
            &ApplicationDraft::new(
                company.id,
                CATEGORY.parse()?,
                "  DÉVELOPPEUR   SYNTHÉTIQUE ",
            )?,
            None,
        )
        .await?;
    assert_eq!(duplicates[0].application.id(), initial.id());
    let other_company = CompanyService::new(db.clone(), clock)
        .create("Autre entreprise synthétique")
        .await?;
    let duplicate_url = ApplicationDraft::new(other_company.id, CATEGORY.parse()?, "Autre poste")?
        .with_fields(ApplicationFields {
            offer_url: Some("https://example.invalid/jobs#another-fragment".into()),
            ..Default::default()
        })?;
    assert_eq!(
        db.application_duplicates(&duplicate_url, None).await?[0]
            .application
            .id(),
        initial.id()
    );
    let changed = draft
        .clone()
        .with_status(ApplicationStatus::Applied, Some("2026-12-06".parse()?))?;
    let editor = ApplicationEditor::new(db.clone(), clock);
    // An update must roll back if writing its history fails.
    sqlx::query("CREATE TRIGGER reject_update_history BEFORE INSERT ON application_status_history WHEN NEW.old_status IS NOT NULL BEGIN SELECT RAISE(ABORT,'synthetic failure'); END").execute(&db.pool).await?;
    assert!(matches!(
        editor.update(&initial, changed.clone()).await,
        Err(ServiceError::Repository(RepositoryError::Unavailable(_)))
    ));
    assert_eq!(db.application(initial.id()).await?.as_ref(), Some(&initial));
    sqlx::query("DROP TRIGGER reject_update_history")
        .execute(&db.pool)
        .await?;
    let sent = editor.update(&initial, changed).await?;
    assert!(matches!(
        editor.update(&initial, draft).await,
        Err(career_application::ServiceError::Repository(
            RepositoryError::Conflict
        ))
    ));
    assert_eq!(sqlx::query_as::<_,(Option<String>,String)>("SELECT old_status,new_status FROM application_status_history WHERE application_id=? AND old_status IS NOT NULL").bind(sent.id().to_string()).fetch_all(&db.pool).await?,vec![(Some("saved".into()),"applied".into())]);
    drop(editor);
    db.close().await;
    let reopened = Database::open(&paths).await?;
    assert_eq!(reopened.application(sent.id()).await?.as_ref(), Some(&sent));
    let page = reopened
        .application_page(&career_application::ApplicationQuery::default(), 0)
        .await?;
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0].company_name, "Entreprise synthétique");
    assert_eq!(page.rows[0].application, sent);
    let row = reopened.application_row(sent.id()).await?;
    assert_eq!(row.as_ref().map(|row| &row.application), Some(&sent));
    assert!(
        reopened
            .application_duplicates(sent.draft(), Some(sent.id()))
            .await?
            .is_empty()
    );
    ApplicationEditor::new(reopened.clone(), clock)
        .delete(sent.id())
        .await?;
    assert!(reopened.application(sent.id()).await?.is_none());
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM application_status_history WHERE application_id=?"
        )
        .bind(sent.id().to_string())
        .fetch_one(&reopened.pool)
        .await?,
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM resume_versions WHERE id=?")
            .bind(version.to_string())
            .fetch_one(&reopened.pool)
            .await?,
        1
    );
    reopened.close().await;
    Ok(())
}

#[tokio::test]
async fn application_query_combines_search_filters_sort_and_pagination() -> TestResult {
    use career_application::{
        ApplicationAdministration, ApplicationEditor, ApplicationQuery, ApplicationSort,
        SortColumn, SortDirection,
    };
    use career_domain::{ApplicationFields, ContractType};
    let (_dir, _paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let cat_1: career_domain::EntityId = CATEGORY.parse()?;
    let cat_2: career_domain::EntityId = "00000000-0000-4000-8000-000000000002".parse()?;
    let alpha = CompanyService::new(db.clone(), clock)
        .create("Alphaktiv")
        .await?;
    let beta = CompanyService::new(db.clone(), clock)
        .create("Betaworks")
        .await?;
    let make = |company: career_domain::EntityId,
                category: career_domain::EntityId,
                title: &str,
                status: ApplicationStatus,
                applied: Option<career_domain::CivilDate>,
                contract: ContractType,
                country: Option<&str>| {
        ApplicationDraft::new(company, category, title)
            .unwrap()
            .with_status(status, applied)
            .unwrap()
            .with_fields(ApplicationFields {
                contract_type: contract,
                country: country.map(str::to_owned),
                ..Default::default()
            })
            .unwrap()
    };
    let service = ApplicationService::new(db.clone(), clock);
    let a1 = service
        .create(make(
            alpha.id,
            cat_1,
            "Développeur Rust",
            ApplicationStatus::Applied,
            Some("2026-12-01".parse()?),
            ContractType::Permanent,
            Some("FR"),
        ))
        .await?;
    let _a2 = service
        .create(make(
            beta.id,
            cat_2,
            "Développeur Java",
            ApplicationStatus::Waiting,
            Some("2026-11-20".parse()?),
            ContractType::Vie,
            Some("CH"),
        ))
        .await?;
    let a3 = service
        .create(make(
            beta.id,
            cat_1,
            "Chef de projet",
            ApplicationStatus::Saved,
            None,
            ContractType::Freelance,
            None,
        ))
        .await?;
    // Recherche plein texte sur entreprise et poste, insensible à la casse.
    let page = db
        .application_page(
            &ApplicationQuery {
                search: "  ALPHA ".into(),
                ..Default::default()
            },
            0,
        )
        .await?;
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0].application.id(), a1.id());
    // Filtres combinés catégorie + contrat + pays.
    let page = db
        .application_page(
            &ApplicationQuery {
                category_id: Some(cat_1),
                contract: Some(ContractType::Freelance),
                country: Some("fr".into()),
                ..Default::default()
            },
            0,
        )
        .await?;
    assert_eq!(page.total, 0);
    let page = db
        .application_page(
            &ApplicationQuery {
                category_id: Some(cat_1),
                contract: Some(ContractType::Freelance),
                ..Default::default()
            },
            0,
        )
        .await?;
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0].application.id(), a3.id());
    // Tri par entreprise croissant, puis filtre de plage de dates (sans date exclue).
    let page = db
        .application_page(
            &ApplicationQuery {
                sort: ApplicationSort {
                    column: SortColumn::Company,
                    direction: SortDirection::Asc,
                },
                ..Default::default()
            },
            0,
        )
        .await?;
    assert_eq!(page.total, 3);
    assert_eq!(page.rows[0].company_name, "Alphaktiv");
    assert_eq!(page.rows[2].company_name, "Betaworks");
    let page = db
        .application_page(
            &ApplicationQuery {
                applied_from: Some("2026-11-25".parse()?),
                ..Default::default()
            },
            0,
        )
        .await?;
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0].application.id(), a1.id());
    // La ligne chargée seule conserve entreprise et catégorie.
    let row = db.application_row(a3.id()).await?.unwrap();
    assert_eq!(row.company_name, "Betaworks");
    assert_eq!(row.category_name, "Full Stack");
    assert!(db.application_row(EntityId::generate()).await?.is_none());
    // Une candidature archivée disparaît de la liste mais reste consultable en fiche.
    sqlx::query("UPDATE applications SET archived_at=? WHERE id=?")
        .bind(NOW)
        .bind(a3.id().to_string())
        .execute(&db.pool)
        .await?;
    assert_eq!(
        db.application_page(&ApplicationQuery::default(), 0)
            .await?
            .total,
        2
    );
    let archived_row = db.application_row(a3.id()).await?.unwrap();
    assert!(archived_row.archived);
    // L'archivage est indépendant du statut et réversible ; total actifs exclut les terminaux.
    let page = db
        .application_page(
            &ApplicationQuery {
                show_archived: true,
                ..Default::default()
            },
            0,
        )
        .await?;
    assert_eq!(page.total, 3);
    assert_eq!(page.active, 2); // a3 archivée exclue des actives, aucun statut terminal
    db.set_application_archived(a3.id(), false, NOW.parse()?)
        .await?;
    assert!(!db.application_row(a3.id()).await?.unwrap().archived);
    assert!(matches!(
        db.set_application_archived(EntityId::generate(), true, NOW.parse()?)
            .await,
        Err(RepositoryError::NotFound)
    ));
    // Historique exact : a1 créée directement "applied", une seule entrée initiale.
    let history = db.application_history(a1.id()).await?;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].old_status, None);
    assert_eq!(history[0].new_status, ApplicationStatus::Applied);
    assert!(
        db.application_history(EntityId::generate())
            .await?
            .is_empty()
    );
    // Un statut terminal est traité comme non actif sans être archivé ; la correction
    // manuelle ajoute une entrée transactionnelle à l'historique.
    let editor = ApplicationEditor::new(db.clone(), clock);
    let mut terminal = db.application(a1.id()).await?.unwrap();
    let draft = terminal
        .draft()
        .clone()
        .with_status(ApplicationStatus::Rejected, Some("2026-12-01".parse()?))?;
    terminal = editor.update(&terminal, draft).await?;
    let page = db.application_page(&ApplicationQuery::default(), 0).await?;
    assert_eq!(page.total, 3);
    assert_eq!(page.active, 2);
    let history = db.application_history(terminal.id()).await?;
    assert_eq!(history.len(), 2);
    assert_eq!(history[1].old_status, Some(ApplicationStatus::Applied));
    assert_eq!(history[1].new_status, ApplicationStatus::Rejected);
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn contacts_crud_search_and_n_to_m_associations_are_non_destructive() -> TestResult {
    use career_application::{
        ContactAdministration, ContactEditor, ContactQuery, ContactRepository, ContactService,
    };
    use career_domain::ContactDraft;
    let (_dir, _paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let company = CompanyService::new(db.clone(), clock)
        .create("Entreprise synthétique")
        .await?;
    let other = CompanyService::new(db.clone(), clock)
        .create("Autre entreprise")
        .await?;
    let service = ContactService::new(db.clone(), clock);
    let mut draft = ContactDraft::new("Camille", "Martin").unwrap();
    draft.company_id = Some(company.id);
    draft.role = Some("RH".into());
    draft.email = Some("camille@example.invalid".into());
    let contact = service.create(draft.clone()).await?;
    // Doublon non bloquant : même nom normalisé + même entreprise.
    let mut duplicate = ContactDraft::new("  camille  ", "MARTIN").unwrap();
    duplicate.company_id = Some(company.id);
    let duplicates = db.contact_duplicates(&duplicate, None).await?;
    assert_eq!(duplicates.len(), 1);
    assert_eq!(duplicates[0].contact.id(), contact.id());
    // Un même contact se lie à deux offres différentes.
    let app_service = ApplicationService::new(db.clone(), clock);
    let first = app_service
        .create(ApplicationDraft::new(
            company.id,
            CATEGORY.parse()?,
            "Poste A",
        )?)
        .await?;
    let second = app_service
        .create(ApplicationDraft::new(
            other.id,
            CATEGORY.parse()?,
            "Poste B",
        )?)
        .await?;
    let editor = ContactEditor::new(db.clone(), clock);
    editor.associate(first.id(), contact.id()).await?;
    editor.associate(second.id(), contact.id()).await?;
    editor.associate(first.id(), contact.id()).await?; // idempotent
    let linked = db.application_contacts(first.id()).await?;
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0].contact.id(), contact.id());
    assert_eq!(
        linked[0].company_name.as_deref(),
        Some("Entreprise synthétique")
    );
    // Retrait non destructif : l'association disparaît, le contact et l'offre restent.
    editor.dissociate(first.id(), contact.id()).await?;
    assert!(db.application_contacts(first.id()).await?.is_empty());
    assert!(db.application_contacts(second.id()).await?.len() == 1);
    assert!(db.contact(contact.id()).await?.is_some());
    assert!(db.application(first.id()).await?.is_some());
    // Association vers une cible inexistante refusée.
    assert!(matches!(
        editor.associate(first.id(), EntityId::generate()).await,
        Err(ServiceError::Repository(RepositoryError::NotFound))
    ));
    // Recherche + pagination + archivage.
    let page = db
        .contact_page(
            &ContactQuery {
                search: "camille".into(),
                show_archived: false,
            },
            0,
        )
        .await?;
    assert_eq!(page.total, 1);
    assert_eq!(page.rows[0].applications, 1); // encore liée à Poste B
    editor.set_archived(contact.id(), true).await?;
    assert_eq!(db.contact_page(&ContactQuery::default(), 0).await?.total, 0);
    assert_eq!(
        db.contact_page(
            &ContactQuery {
                show_archived: true,
                ..Default::default()
            },
            0
        )
        .await?
        .total,
        1
    );
    // Mise à jour atomique avec rejet du snapshot obsolète, comme les candidatures.
    let stale = db.contact(contact.id()).await?.unwrap();
    let mut updated = ContactDraft::new("Camille", "Martin").unwrap();
    updated.company_id = Some(company.id);
    updated.phone = Some("+41 00 000 00 00".into());
    let updated = editor.update(&stale, updated).await?;
    assert!(matches!(
        editor
            .update(&stale, ContactDraft::new("X", "Y").unwrap())
            .await,
        Err(ServiceError::Repository(RepositoryError::Conflict))
    ));
    assert_eq!(
        db.contact(contact.id())
            .await?
            .unwrap()
            .draft()
            .phone
            .as_deref(),
        Some("+41 00 000 00 00")
    );
    // Suppression : associations retirées, contact supprimé, historique des événements conservé.
    sqlx::query("INSERT INTO application_events(id,application_id,contact_id,type,occurred_at,notes,created_at,updated_at) VALUES(?,?,?,'note',?,'historique conservé',?,?)")
        .bind(EntityId::generate().to_string()).bind(second.id().to_string()).bind(contact.id().to_string())
        .bind(NOW).bind(NOW).bind(NOW).execute(&db.pool).await?;
    editor.delete(contact.id()).await?;
    assert!(db.contact(contact.id()).await?.is_none());
    assert!(db.application_contacts(second.id()).await?.is_empty());
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM application_events WHERE notes='historique conservé'"
        )
        .fetch_one(&db.pool)
        .await?,
        1
    );
    assert!(matches!(
        editor.delete(contact.id()).await,
        Err(ServiceError::Repository(RepositoryError::NotFound))
    ));
    let _ = updated;
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn interviews_support_multiple_reschedule_cancel_and_preserve_history() -> TestResult {
    use career_application::{ApplicationEditor, InterviewEditor};
    use career_domain::{InterviewDraft, InterviewState, InterviewType};
    let (_dir, _paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let company = CompanyService::new(db.clone(), clock)
        .create("Entreprise synthétique")
        .await?;
    let application = ApplicationService::new(db.clone(), clock)
        .create(ApplicationDraft::new(
            company.id,
            CATEGORY.parse()?,
            "Poste A",
        )?)
        .await?;
    let editor = InterviewEditor::new(db.clone(), clock);
    let draft = |title: &str, starts_at: &str| InterviewDraft {
        title: title.into(),
        kind: InterviewType::Hr,
        starts_at: starts_at.parse().unwrap(),
        timezone: "Europe/Paris".into(),
        duration_minutes: Some(45),
        location: Some("Visio".into()),
        meeting_url: Some("https://meet.example.invalid/x".into()),
        result: None,
        notes: String::new(),
    };
    let first = editor
        .create(
            application.id(),
            draft("Entretien RH", "2026-12-10T09:00:00.000Z"),
        )
        .await?;
    let second = editor
        .create(
            application.id(),
            draft("Entretien technique", "2026-12-12T13:00:00.000Z"),
        )
        .await?;
    // Plusieurs entretiens par candidature, triés par instant.
    let list = editor.list(application.id()).await?;
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id(), first.id());
    assert_eq!(list[1].id(), second.id());
    assert_eq!(list[0].draft().timezone, "Europe/Paris");
    // Report : nouvel instant + état conservé + événement d'historique.
    let mut moved = second.draft().clone();
    moved.starts_at = "2026-12-15T14:30:00.000Z".parse()?;
    let moved = editor
        .update(&second, moved, InterviewState::Planned)
        .await?;
    assert_eq!(
        moved.draft().starts_at.to_string(),
        "2026-12-15T14:30:00.000Z"
    );
    // Annulation : état changé, historique préservé.
    let cancelled = editor
        .update(&first, first.draft().clone(), InterviewState::Cancelled)
        .await?;
    assert_eq!(cancelled.state(), InterviewState::Cancelled);
    // Snapshot obsolète refusé.
    assert!(matches!(
        editor
            .update(&second, second.draft().clone(), InterviewState::Planned)
            .await,
        Err(ServiceError::Repository(RepositoryError::Conflict))
    ));
    // Historique : création x2 + report + annulation, ordre chronologique.
    let events = sqlx::query_as::<_, (String, String)>("SELECT type,notes FROM application_events WHERE application_id=? AND type='interview' ORDER BY occurred_at,rowid")
        .bind(application.id().to_string())
        .fetch_all(&db.pool)
        .await?;
    assert_eq!(events.len(), 4);
    assert!(events[0].1.contains("Entretien RH"));
    assert!(events[2].1.contains("reporté"));
    assert!(events[3].1.contains("annulé"));
    // La suppression de la candidature emporte les entretiens (CASCADE) mais pas les événements d'autres origines.
    ApplicationEditor::new(db.clone(), clock)
        .delete(application.id())
        .await?;
    assert!(editor.list(application.id()).await?.is_empty());
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn upcoming_interviews_are_sorted_planned_only_and_interaction_is_derived() -> TestResult {
    use career_application::{ApplicationEditor, InterviewEditor};
    use career_domain::{InterviewDraft, InterviewState, InterviewType};
    let (_dir, _paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let company = CompanyService::new(db.clone(), clock)
        .create("Entreprise synthétique")
        .await?;
    let app_a = ApplicationService::new(db.clone(), clock)
        .create(ApplicationDraft::new(
            company.id,
            CATEGORY.parse()?,
            "Poste A",
        )?)
        .await?;
    let app_b = ApplicationService::new(db.clone(), clock)
        .create(ApplicationDraft::new(
            company.id,
            CATEGORY.parse()?,
            "Poste B",
        )?)
        .await?;
    let app_c = ApplicationService::new(db.clone(), clock)
        .create(ApplicationDraft::new(
            company.id,
            CATEGORY.parse()?,
            "Poste C",
        )?)
        .await?;
    let editor = InterviewEditor::new(db.clone(), clock);
    let draft = |title: &str, starts_at: &str| InterviewDraft {
        title: title.into(),
        kind: InterviewType::Technical,
        starts_at: starts_at.parse().unwrap(),
        timezone: "Europe/Paris".into(),
        duration_minutes: None,
        location: None,
        meeting_url: None,
        result: None,
        notes: String::new(),
    };
    let planned_a = editor
        .create(app_a.id(), draft("Entretien A", "2026-12-10T09:00:00.000Z"))
        .await?;
    let cancelled = editor
        .create(
            app_a.id(),
            draft("Entretien annulé", "2026-12-09T09:00:00.000Z"),
        )
        .await?;
    let _ = editor
        .update(
            &cancelled,
            cancelled.draft().clone(),
            InterviewState::Cancelled,
        )
        .await?;
    let completed = editor
        .create(
            app_a.id(),
            draft("Entretien terminé", "2026-12-08T09:00:00.000Z"),
        )
        .await?;
    let _ = editor
        .update(
            &completed,
            completed.draft().clone(),
            InterviewState::Completed,
        )
        .await?;
    editor
        .create(app_b.id(), draft("Entretien B", "2026-12-20T09:00:00.000Z"))
        .await?;
    // Échéances : planifiés seuls, triés par instant croissant, annulés/terminés exclus.
    let upcoming = editor.upcoming().await?;
    assert_eq!(upcoming.len(), 2);
    assert_eq!(upcoming[0].interview.id(), planned_a.id());
    assert_eq!(upcoming[1].interview.application_id(), app_b.id());
    assert_eq!(upcoming[0].application_title, "Poste A");
    assert_eq!(
        upcoming[0].company_name.as_deref(),
        Some("Entreprise synthétique")
    );
    // Dernière interaction dérivée des événements (MAX occurred_at), None sans événement.
    let applications = ApplicationEditor::new(db.clone(), clock);
    assert_eq!(
        applications.last_interaction(app_a.id()).await?,
        Some(NOW.parse()?)
    );
    assert_eq!(applications.last_interaction(app_c.id()).await?, None);
    // Timeline : 4 créations + 2 changements d'état, les plus récents d'abord.
    let events = applications.recent_events(10).await?;
    assert_eq!(events.len(), 6);
    assert!(events.iter().all(|event| event.kind == "interview"));
    assert_eq!(events[0].notes, "Entretien planifié : Entretien B");
    assert!(events.iter().any(|event| event.notes.contains("annulé")));
    assert!(events.iter().any(|event| event.notes.contains("terminé")));
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn catalog_fields_and_archives_survive_reopening() -> TestResult {
    let (_dir, paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let service = CatalogService::new(db.clone(), clock);
    let mut input = CompanyInput::new("Entreprise synthétique");
    input.website = "https://example.invalid/".into();
    input.careers_url = "https://example.invalid/jobs".into();
    input.sector = "Informatique".into();
    input.country = "fr".into();
    input.notes = "Notes synthétiques\nDeuxième ligne".into();
    let company = service.save_company(None, input.clone()).await?;
    let category = service
        .save_category(None, CategoryInput::new("Catégorie synthétique", "#AABBCC"))
        .await?;
    assert!(matches!(
        service
            .save_category(
                None,
                CategoryInput::new("  CATÉGORIE   synthétique ", "#aabbcc")
            )
            .await,
        Err(ServiceError::Repository(RepositoryError::Conflict))
    ));
    service.archive_company(company.id, true).await?;
    service.archive_category(category.id, true).await?;
    // Editing an archived record must preserve its archive state.
    input.notes.push_str("\nÉditée en archive");
    service
        .save_company(Some(company.id), input.clone())
        .await?;
    service
        .save_category(
            Some(category.id),
            CategoryInput::new("Catégorie renommée", "#112233"),
        )
        .await?;
    drop(service);
    db.close().await;
    let reopened = Database::open(&paths).await?;
    let restored = reopened
        .company(company.id)
        .await?
        .ok_or("company missing")?;
    assert_eq!(
        restored.website.as_deref(),
        Some("https://example.invalid/")
    );
    assert_eq!(restored.careers_url, Some(input.careers_url));
    assert_eq!(restored.sector, Some(input.sector));
    assert_eq!(restored.country.as_deref(), Some("FR"));
    assert_eq!(restored.notes, input.notes);
    assert_eq!(restored.created_at, company.created_at);
    assert_eq!(restored.archived_at, Some(clock.0));
    let restored_category = reopened
        .category(category.id)
        .await?
        .ok_or("category missing")?;
    assert_eq!(restored_category.name, "Catégorie renommée");
    assert_eq!(restored_category.color, "#112233");
    assert_eq!(restored_category.archived_at, Some(clock.0));
    assert!(reopened.companies().await?.is_empty());
    assert!(
        !reopened
            .categories()
            .await?
            .iter()
            .any(|item| item.id == category.id)
    );
    let service = CatalogService::new(reopened.clone(), clock);
    service.archive_company(company.id, false).await?;
    service.archive_category(category.id, false).await?;
    assert_eq!(reopened.companies().await?[0].id, company.id);
    assert!(
        reopened
            .categories()
            .await?
            .iter()
            .any(|item| item.id == category.id)
    );
    reopened.close().await;
    Ok(())
}

#[tokio::test]
async fn contact_relations_and_reminder_ownership_preserve_history() -> TestResult {
    let (_dir, _paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let company = CompanyService::new(db.clone(), clock)
        .create("Entreprise synthétique")
        .await?;
    let service = ApplicationService::new(db.clone(), clock);
    let first = service
        .create(ApplicationDraft::new(
            company.id,
            CATEGORY.parse()?,
            "Poste A",
        )?)
        .await?;
    let second = service
        .create(ApplicationDraft::new(
            company.id,
            CATEGORY.parse()?,
            "Poste B",
        )?)
        .await?;
    let contact = EntityId::generate().to_string();
    sqlx::query("INSERT INTO contacts(id,first_name,created_at,updated_at) VALUES(?,'Contact synthétique',?,?)").bind(&contact).bind(NOW).bind(NOW).execute(&db.pool).await?;
    for application in [&first, &second] {
        sqlx::query("INSERT INTO application_contacts VALUES(?,?)")
            .bind(application.id().to_string())
            .bind(&contact)
            .execute(&db.pool)
            .await?;
    }
    assert!(
        sqlx::query("INSERT INTO application_contacts VALUES(?,?)")
            .bind(first.id().to_string())
            .bind(&contact)
            .execute(&db.pool)
            .await
            .is_err()
    );
    sqlx::query("INSERT INTO application_events(id,application_id,contact_id,type,occurred_at,notes,created_at,updated_at) VALUES(?,?,?,'note',?,'Synthetic preserved history',?,?)")
        .bind(EntityId::generate().to_string()).bind(first.id().to_string()).bind(&contact).bind(NOW).bind(NOW).bind(NOW).execute(&db.pool).await?;
    sqlx::query("DELETE FROM contacts WHERE id=?")
        .bind(&contact)
        .execute(&db.pool)
        .await?;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM application_contacts")
            .fetch_one(&db.pool)
            .await?,
        0
    );
    assert_eq!(
        sqlx::query_as::<_, (Option<String>, String)>(
            "SELECT contact_id,notes FROM application_events"
        )
        .fetch_one(&db.pool)
        .await?,
        (None, "Synthetic preserved history".into())
    );
    let interview = EntityId::generate().to_string();
    sqlx::query("INSERT INTO interviews(id,application_id,title,type,starts_at,timezone,status,created_at,updated_at) VALUES(?,?,'Entretien synthétique','hr',?,'Europe/Paris','planned',?,?)")
        .bind(&interview).bind(first.id().to_string()).bind(NOW).bind(NOW).bind(NOW).execute(&db.pool).await?;
    for (application, success) in [(&second, false), (&first, true)] {
        let result=sqlx::query("INSERT INTO reminders(id,application_id,interview_id,origin,title,due_at,created_at,updated_at) VALUES(?,?,?,'manual','Rappel synthétique',?,?,?)")
            .bind(EntityId::generate().to_string()).bind(application.id().to_string()).bind(&interview).bind(NOW).bind(NOW).bind(NOW).execute(&db.pool).await;
        assert_eq!(result.is_ok(), success);
    }
    for success in [true, false] {
        let result=sqlx::query("INSERT INTO reminders(id,application_id,rule_id,origin,title,due_at,dedup_key,created_at,updated_at) VALUES(?,?,'00000000-0000-4000-9000-000000000001','automatic','Rappel synthétique',?,'synthetic-event-key',?,?)")
            .bind(EntityId::generate().to_string()).bind(first.id().to_string()).bind(NOW).bind(NOW).bind(NOW).execute(&db.pool).await;
        assert_eq!(result.is_ok(), success);
    }
    assert!(
        sqlx::query(
            "UPDATE reminders SET delivery_status='in_flight' WHERE dedup_key='synthetic-event-key'"
        )
        .execute(&db.pool)
        .await
        .is_err()
    );
    assert!(
        sqlx::query(
            "UPDATE reminders SET delivery_status='delivered' WHERE dedup_key='synthetic-event-key'"
        )
        .execute(&db.pool)
        .await
        .is_err()
    );
    db.close().await;
    Ok(())
}
#[derive(Clone, Copy)]
struct FixedClock(UtcInstant);
impl Clock for FixedClock {
    fn now(&self) -> Result<UtcInstant, ClockError> {
        Ok(self.0)
    }
}
async fn fixture() -> Result<(tempfile::TempDir, StoragePaths, Database), Box<dyn std::error::Error>>
{
    let dir = tempfile::Builder::new()
        .prefix("career product spaces ")
        .tempdir()?;
    let paths = StoragePaths::new(dir.path(), StorageNamespace::Product);
    let db = Database::open(&paths).await?;
    Ok((dir, paths, db))
}

#[tokio::test]
async fn resume_import_is_atomic_and_rejects_missing_invalid_and_traversal() -> TestResult {
    use crate::storage::FileStore;
    use career_application::{DocumentError, DocumentStore, ResumeEditor, ServiceError};
    use career_domain::{MAX_RESUME_BYTES, ResumeDraft};
    let (dir, paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let store = FileStore::new(paths.root());
    let editor = ResumeEditor::new(db.clone(), store.clone(), clock);
    let resume = editor
        .create(ResumeDraft {
            name: "CV Full Stack".into(),
            category_id: Some(CATEGORY.parse()?),
            language: "fr".into(),
        })
        .await?;
    // Fichier source synthétique.
    let source = dir.path().join("Mon CV.pdf");
    std::fs::write(&source, b"%PDF-synthetic")?;
    let first = editor
        .import_version(resume.id(), &source, MAX_RESUME_BYTES)
        .await?;
    assert_eq!(first.version_number(), 1);
    assert_eq!(
        first.relative_path(),
        format!("resumes/{}/v1.pdf", resume.id())
    );
    assert_eq!(first.size_bytes(), 14);
    let stored = paths.root().join(first.relative_path());
    assert_eq!(std::fs::read(&stored)?, b"%PDF-synthetic");
    // SHA-256 réel du contenu.
    use sha2::{Digest, Sha256};
    let expected = format!("{:x}", Sha256::digest(b"%PDF-synthetic"));
    assert_eq!(first.sha256(), expected);
    // Deuxième import : v2, l'ancien fichier reste intact.
    let second = editor
        .import_version(resume.id(), &source, MAX_RESUME_BYTES)
        .await?;
    assert_eq!(second.version_number(), 2);
    assert!(stored.exists());
    assert_eq!(editor.versions(resume.id()).await?.len(), 2);
    let rows = editor.list().await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].version_count, 2);
    assert!(!rows[0].resume.is_archived());
    // Fichier absent.
    assert!(matches!(
        editor
            .import_version(
                resume.id(),
                &dir.path().join("absent.pdf"),
                MAX_RESUME_BYTES
            )
            .await,
        Err(ServiceError::Document(DocumentError::NotFound(_)))
    ));
    // Extension refusée avant tout accès disque.
    let txt = dir.path().join("notes.txt");
    std::fs::write(&txt, b"x")?;
    assert!(matches!(
        editor
            .import_version(resume.id(), &txt, MAX_RESUME_BYTES)
            .await,
        Err(ServiceError::Document(DocumentError::Extension(_)))
    ));
    // Taille dépassée.
    assert!(matches!(
        editor.import_version(resume.id(), &source, 4).await,
        Err(ServiceError::Document(DocumentError::TooLarge { limit: 4 }))
    ));
    // Traversée de chemin refusée par le store.
    assert!(matches!(
        store
            .import_atomic(&source, "resumes/../escape.pdf", MAX_RESUME_BYTES)
            .await,
        Err(DocumentError::UnsafePath)
    ));
    assert!(!paths.root().join("escape.pdf").exists());
    // Échec de la ligne en base : le fichier copié est nettoyé (resume inconnu -> NotFound FK).
    let unknown = career_domain::EntityId::generate();
    assert!(matches!(
        editor
            .import_version(unknown, &source, MAX_RESUME_BYTES)
            .await,
        Err(ServiceError::Repository(RepositoryError::NotFound))
    ));
    assert!(
        !paths
            .root()
            .join(format!("resumes/{unknown}/v1.pdf"))
            .exists()
    );
    // Archivage atomique + snapshot obsolète refusé.
    let archived = editor
        .update(
            &resume,
            ResumeDraft {
                name: resume.name().into(),
                category_id: resume.category_id(),
                language: "fr".into(),
            },
            true,
        )
        .await?;
    assert!(archived.is_archived());
    assert!(matches!(
        editor
            .update(
                &resume,
                ResumeDraft {
                    name: "x".into(),
                    category_id: None,
                    language: "fr".into()
                },
                false
            )
            .await,
        Err(ServiceError::Repository(RepositoryError::Conflict))
    ));
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn linked_version_stays_identical_and_referenced_delete_is_refused() -> TestResult {
    use crate::storage::FileStore;
    use career_application::ResumeEditor;
    use career_domain::{ApplicationFields, MAX_RESUME_BYTES, ResumeDraft};
    let (dir, paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let store = FileStore::new(paths.root());
    let resumes = ResumeEditor::new(db.clone(), store, clock);
    let resume = resumes
        .create(ResumeDraft {
            name: "CV principal".into(),
            category_id: Some(CATEGORY.parse()?),
            language: "fr".into(),
        })
        .await?;
    let source = dir.path().join("cv.pdf");
    std::fs::write(&source, b"%PDF-v1")?;
    let v1 = resumes
        .import_version(resume.id(), &source, MAX_RESUME_BYTES)
        .await?;
    // Candidature liée à la version exacte v1.
    let company = CompanyService::new(db.clone(), clock)
        .create("Entreprise synthétique")
        .await?;
    let application = ApplicationService::new(db.clone(), clock)
        .create(
            ApplicationDraft::new(company.id, CATEGORY.parse()?, "Poste A")?.with_fields(
                ApplicationFields {
                    resume_version_id: Some(v1.id()),
                    ..Default::default()
                },
            )?,
        )
        .await?;
    // Import de v2 : v1 reste identique et toujours référencée.
    std::fs::write(&source, b"%PDF-v2-longer")?;
    let v2 = resumes
        .import_version(resume.id(), &source, MAX_RESUME_BYTES)
        .await?;
    assert_eq!(v2.version_number(), 2);
    let stored = db
        .application(application.id())
        .await?
        .expect("candidature présente");
    assert_eq!(stored.draft().fields().resume_version_id, Some(v1.id()));
    let v1_again = resumes.versions(resume.id()).await?;
    let v1_row = v1_again.iter().find(|v| v.id() == v1.id()).unwrap();
    assert_eq!(v1_row.sha256(), v1.sha256());
    assert_eq!(
        std::fs::read(paths.root().join(v1.relative_path()))?,
        b"%PDF-v1"
    );
    // Suppression d'une version référencée refusée ; non référencée acceptée + fichier supprimé.
    assert!(matches!(
        resumes.delete_version(&v1).await,
        Err(ServiceError::Repository(RepositoryError::Reference))
    ));
    resumes.delete_version(&v2).await?;
    assert!(!paths.root().join(v2.relative_path()).exists());
    assert_eq!(resumes.usages(v1.id()).await?, 1);
    // Défaut de CV par catégorie.
    assert_eq!(resumes.default_for_category(CATEGORY.parse()?).await?, None);
    resumes
        .set_default_for_category(CATEGORY.parse()?, resume.id())
        .await?;
    assert_eq!(
        resumes.default_for_category(CATEGORY.parse()?).await?,
        Some(resume.id())
    );
    let choices = resumes.version_choices().await?;
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].version_id, v1.id());
    assert_eq!(choices[0].resume_name, "CV principal");
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn version_export_copies_without_touching_the_stored_file() -> TestResult {
    use crate::storage::FileStore;
    use career_application::{DocumentStore, ResumeEditor};
    use career_domain::{MAX_RESUME_BYTES, ResumeDraft};
    let (dir, paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let store = FileStore::new(paths.root());
    let resumes = ResumeEditor::new(db.clone(), store.clone(), clock);
    let resume = resumes
        .create(ResumeDraft {
            name: "CV export".into(),
            category_id: None,
            language: "en".into(),
        })
        .await?;
    let source = dir.path().join("cv v1.pdf");
    std::fs::write(&source, b"%PDF-v1")?;
    let v1 = resumes
        .import_version(resume.id(), &source, MAX_RESUME_BYTES)
        .await?;
    // Export vers un dossier choisi : copie identique, version stockée inchangée.
    let export_dir = dir.path().join("exports");
    let exported = resumes.export_version(v1.id(), &export_dir).await?;
    assert_eq!(exported, export_dir.join("cv v1.pdf"));
    assert_eq!(std::fs::read(&exported)?, b"%PDF-v1");
    assert_eq!(
        std::fs::read(paths.root().join(v1.relative_path()))?,
        b"%PDF-v1"
    );
    assert_eq!(
        resumes.versions(resume.id()).await?[0].sha256(),
        v1.sha256()
    );
    // Une seconde export au même endroit est refusé (pas d'écrasement).
    assert!(resumes.export_version(v1.id(), &export_dir).await.is_err());
    // Nom original dangereux refusé.
    assert!(matches!(
        store
            .copy_out(v1.relative_path(), "../escape.pdf", &export_dir)
            .await,
        Err(career_application::DocumentError::UnsafePath)
    ));
    // Copie de travail pour ouverture externe.
    let work = dir.path().join("work");
    let copy = resumes.prepare_external_copy(v1.id(), &work).await?;
    assert_eq!(std::fs::read(&copy)?, b"%PDF-v1");
    assert!(paths.root().join(v1.relative_path()).exists());
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn reminder_rules_generate_and_cancel_transactionally_with_fixed_clock() -> TestResult {
    use career_application::{ApplicationEditor, InterviewEditor, ReminderEditor};
    use career_domain::{
        ApplicationDraft, ApplicationStatus, InterviewDraft, InterviewState, InterviewType,
        ReminderStatus,
    };
    let (_dir, _paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let company = CompanyService::new(db.clone(), clock)
        .create("Entreprise synthétique")
        .await?;
    let reminders = ReminderEditor::new(db.clone(), clock);
    let interviews = InterviewEditor::new(db.clone(), clock);
    let applications = ApplicationService::new(db.clone(), clock);
    let pending = |id| {
        let db = db.clone();
        let clock = FixedClock(NOW.parse().unwrap());
        async move {
            ReminderEditor::new(db, clock)
                .pending()
                .await
                .unwrap()
                .into_iter()
                .filter(|r| r.application_id == id)
                .collect::<Vec<_>>()
        }
    };
    // Application envoyée à NOW : règle applied +7 jours, échéance J+7 exacte.
    let app = applications
        .create(
            ApplicationDraft::new(company.id, CATEGORY.parse()?, "Poste A")?
                .with_status(ApplicationStatus::Applied, Some("2026-12-06".parse()?))?,
        )
        .await?;
    let list = pending(app.id()).await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].due_at.to_string(), "2026-12-13T12:00:00.000Z");
    assert_eq!(list[0].status, ReminderStatus::Pending);
    // Réponse reçue : le rappel automatique est annulé (transaction log_event + recalc).
    reminders
        .log_event(app.id(), "response", "Réponse reçue")
        .await?;
    assert!(pending(app.id()).await.is_empty());
    // Sans réponse, statut terminal : tout est annulé.
    let app2 = applications
        .create(
            ApplicationDraft::new(company.id, CATEGORY.parse()?, "Poste B")?
                .with_status(ApplicationStatus::Applied, Some("2026-12-06".parse()?))?,
        )
        .await?;
    assert_eq!(pending(app2.id()).await.len(), 1);
    let before = db.application(app2.id()).await?.unwrap();
    let after = ApplicationEditor::new(db.clone(), clock)
        .update(
            &before,
            ApplicationDraft::new(company.id, CATEGORY.parse()?, "Poste B")?
                .with_status(ApplicationStatus::Rejected, Some("2026-12-06".parse()?))?,
        )
        .await?;
    assert_eq!(after.draft().status(), ApplicationStatus::Rejected);
    assert!(pending(app2.id()).await.is_empty());
    // Règle saved +2 jours sur une candidature enregistrée.
    let app3 = applications
        .create(ApplicationDraft::new(
            company.id,
            CATEGORY.parse()?,
            "Poste C",
        )?)
        .await?;
    let list = pending(app3.id()).await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].due_at.to_string(), "2026-12-08T12:00:00.000Z");
    // Entretien planifié à J+2 09:00 : rappels J-1 et H-1.
    let draft = InterviewDraft {
        title: "Entretien RH".into(),
        kind: InterviewType::Hr,
        starts_at: "2026-12-08T09:00:00.000Z".parse()?,
        timezone: "Europe/Paris".into(),
        duration_minutes: Some(30),
        location: None,
        meeting_url: None,
        result: None,
        notes: String::new(),
    };
    let interview = interviews.create(app3.id(), draft).await?;
    let mut list = pending(app3.id()).await;
    list.sort_by(|a, b| a.due_at.to_string().cmp(&b.due_at.to_string()));
    assert_eq!(list.len(), 3); // entretien J-1, entretien H-1, saved +2j (triés par échéance)
    assert_eq!(list[0].due_at.to_string(), "2026-12-07T09:00:00.000Z");
    assert_eq!(list[1].due_at.to_string(), "2026-12-08T08:00:00.000Z");
    assert_eq!(list[2].due_at.to_string(), "2026-12-08T12:00:00.000Z");
    // Report de l'entretien : les rappels J-1/H-1 sont recalculés sur le nouvel instant.
    let mut moved = interview.draft().clone();
    moved.starts_at = "2026-12-15T14:30:00.000Z".parse()?;
    let moved = interviews
        .update(&interview, moved, InterviewState::Planned)
        .await?;
    let mut list = pending(app3.id()).await;
    list.sort_by(|a, b| a.due_at.to_string().cmp(&b.due_at.to_string()));
    assert_eq!(list.len(), 3);
    assert_eq!(list[1].due_at.to_string(), "2026-12-14T14:30:00.000Z");
    assert_eq!(list[2].due_at.to_string(), "2026-12-15T13:30:00.000Z");
    assert!(list.iter().all(|r| {
        r.interview_id != Some(interview.id())
            || r.due_at
                >= "2026-12-14T14:30:00.000Z"
                    .parse::<career_domain::UtcInstant>()
                    .unwrap()
    }));
    // Annulation de l'entretien : ses rappels automatiques disparaissent.
    interviews
        .update(&moved, moved.draft().clone(), InterviewState::Cancelled)
        .await?;
    let list = pending(app3.id()).await;
    assert_eq!(list.len(), 1); // seul le rappel saved +2j reste
    // Rappel manuel préservé malgré les recalculs.
    let manual = reminders
        .add_manual(
            app3.id(),
            "Appeler le recruteur".into(),
            "2026-12-07T09:00:00.000Z".parse()?,
        )
        .await?;
    reminders
        .log_event(app3.id(), "note", "note interne")
        .await?;
    let list = pending(app3.id()).await;
    assert!(list.iter().any(|r| r.id == manual.id));
    // Mise à jour de règle : offset applied ramené à 3 jours, régénération globale.
    let rules = reminders.rules().await?;
    let applied_rule = rules
        .iter()
        .find(|r| r.event_type == career_domain::RuleEventType::Applied)
        .unwrap();
    reminders
        .update_rule(applied_rule.id, 3, career_domain::OffsetUnit::Days, true)
        .await?;
    // app est répondue (rien), app2 est terminal (rien) : aucune régénération sur celles-ci.
    assert!(pending(app.id()).await.is_empty());
    assert!(pending(app2.id()).await.is_empty());
    // Nouvelle candidature envoyée sans réponse : échéance à J+3.
    let app4 = applications
        .create(
            ApplicationDraft::new(company.id, CATEGORY.parse()?, "Poste D")?
                .with_status(ApplicationStatus::Applied, Some("2026-12-06".parse()?))?,
        )
        .await?;
    let list = pending(app4.id()).await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].due_at.to_string(), "2026-12-09T12:00:00.000Z");
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn empty_database_seed_reopen_and_settings_preservation() -> TestResult {
    let (_dir, paths, db) = fixture().await?;
    assert_eq!(db.categories().await?.len(), 10);
    assert!(db.companies().await?.is_empty());
    assert_eq!(db.appearance().await?, Appearance::System);
    db.set_appearance(Appearance::Dark, NOW.parse()?).await?;
    sqlx::query("UPDATE categories SET name='Catégorie personnalisée' WHERE id=?")
        .bind(CATEGORY)
        .execute(&db.pool)
        .await?;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM reminder_rules")
            .fetch_one(&db.pool)
            .await?,
        8
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM sqlite_schema WHERE name IN ('probe','poc_reminders')"
        )
        .fetch_one(&db.pool)
        .await?,
        0
    );
    db.close().await;
    let reopened = Database::open(&paths).await?;
    assert_eq!(reopened.appearance().await?, Appearance::Dark);
    assert_eq!(reopened.categories().await?.len(), 10);
    assert!(
        reopened
            .categories()
            .await?
            .iter()
            .any(|c| c.name == "Catégorie personnalisée")
    );
    reopened.close().await;
    assert!(
        Database::open(&StoragePaths::new(paths.root(), StorageNamespace::Phase0))
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn schema_version_one_upgrades_without_losing_existing_rows() -> TestResult {
    let dir = tempfile::tempdir()?;
    let paths = StoragePaths::new(dir.path(), StorageNamespace::Product);
    paths.initialize()?;
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(paths.database())
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await?;
    let migration_dir = dir.path().join("v1-migrations");
    std::fs::create_dir(&migration_dir)?;
    std::fs::write(
        migration_dir.join("0001_schema.sql"),
        include_str!("../../migrations/product/0001_schema.sql"),
    )?;
    let initial = sqlx::migrate::Migrator::new(migration_dir.as_path()).await?;
    initial.run(&pool).await?;
    let id = EntityId::generate().to_string();
    sqlx::query("INSERT INTO companies(id,name,normalized_name,created_at,updated_at) VALUES(?,'Entreprise synthétique','entreprise synthétique',?,?)")
        .bind(&id).bind(NOW).bind(NOW).execute(&pool).await?;
    pool.close().await;
    let db = Database::open(&paths).await?;
    assert_eq!(db.companies().await?[0].id.to_string(), id);
    assert_eq!(db.categories().await?.len(), 10);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM _sqlx_migrations WHERE success=1")
            .fetch_one(&db.pool)
            .await?,
        2
    );
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn physical_connections_enforce_fk_wal_timeout_and_contention() -> TestResult {
    let (_dir, _paths, db) = fixture().await?;
    let mut connections = Vec::new();
    for _ in 0..4 {
        connections.push(db.pool.acquire().await?);
    }
    for connection in &mut connections {
        assert_eq!(
            sqlx::query_scalar::<_, i64>("PRAGMA foreign_keys")
                .fetch_one(&mut **connection)
                .await?,
            1
        );
        assert_eq!(
            sqlx::query_scalar::<_, String>("PRAGMA journal_mode")
                .fetch_one(&mut **connection)
                .await?,
            "wal"
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("PRAGMA busy_timeout")
                .fetch_one(&mut **connection)
                .await?,
            2000
        );
        assert!(
            sqlx::query("INSERT INTO application_contacts VALUES(?,?)")
                .bind(EntityId::generate().to_string())
                .bind(EntityId::generate().to_string())
                .execute(&mut **connection)
                .await
                .is_err()
        );
    }
    drop(connections);
    let mut lock = db.pool.begin().await?;
    sqlx::query("UPDATE settings SET value_json='\"light\"' WHERE key='appearance.theme'")
        .execute(&mut *lock)
        .await?;
    let started = std::time::Instant::now();
    assert!(
        db.set_appearance(Appearance::Dark, NOW.parse()?)
            .await
            .is_err()
    );
    assert!(started.elapsed() >= Duration::from_millis(1800));
    lock.rollback().await?;
    assert_eq!(db.appearance().await?, Appearance::System);
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn services_use_injected_clock_and_transactions_are_atomic() -> TestResult {
    let (_dir, paths, db) = fixture().await?;
    let clock = FixedClock(NOW.parse()?);
    let company_service = CompanyService::new(db.clone(), clock);
    assert!(company_service.create(" ").await.is_err());
    assert!(db.companies().await?.is_empty());
    let company = company_service.create("  Entreprise synthétique  ").await?;
    assert_eq!(company.created_at, clock.0);
    assert_eq!(
        db.companies().await?[0].name.as_str(),
        "Entreprise synthétique"
    );
    assert!(matches!(
        db.insert_company(&company).await,
        Err(RepositoryError::Conflict)
    ));
    let service = ApplicationService::new(db.clone(), clock);
    let draft = ApplicationDraft::new(company.id, CATEGORY.parse()?, "Poste synthétique")?
        .with_status(ApplicationStatus::Applied, Some("2026-12-01".parse()?))?;
    let application = service.create(draft.clone()).await?;
    assert_eq!(
        db.application(application.id()).await?,
        Some(application.clone())
    );
    assert_eq!(application.created_at(), clock.0);
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT new_status FROM application_status_history WHERE application_id=?"
        )
        .bind(application.id().to_string())
        .fetch_one(&db.pool)
        .await?,
        "applied"
    );
    assert_eq!(db.application(EntityId::generate()).await?, None);
    let invalid =
        ApplicationDraft::new(EntityId::generate(), CATEGORY.parse()?, "Poste synthétique")?;
    assert!(service.create(invalid).await.is_err());
    sqlx::raw_sql("CREATE TRIGGER fail_history BEFORE INSERT ON application_status_history BEGIN SELECT RAISE(ABORT,'synthetic history failure'); END;").execute(&db.pool).await?;
    assert!(service.create(draft).await.is_err());
    // Both failed creations leave neither a candidate row nor partial history.
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM applications")
            .fetch_one(&db.pool)
            .await?,
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM application_status_history")
            .fetch_one(&db.pool)
            .await?,
        1
    );
    db.close().await;
    let reopened = Database::open(&paths).await?;
    assert_eq!(
        reopened.application(application.id()).await?,
        Some(application)
    );
    reopened.close().await;
    Ok(())
}

#[tokio::test]
async fn invalid_schema_values_are_refused_and_missing_preferences_are_errors() -> TestResult {
    let (_dir, _paths, db) = fixture().await?;
    let company = CompanyService::new(db.clone(), FixedClock(NOW.parse()?))
        .create("Entreprise synthétique")
        .await?;
    for (status, date) in [
        ("unknown", Some("2026-12-01")),
        ("applied", None),
        ("applied", Some("2025-02-29")),
        ("saved", Some("2026-12-01T00:00:00Z")),
    ] {
        assert!(sqlx::query("INSERT INTO applications(id,company_id,category_id,title,status,applied_date,created_at,updated_at) VALUES(?,?,?,'Poste',?,?,?,?)")
            .bind(EntityId::generate().to_string()).bind(company.id.to_string()).bind(CATEGORY).bind(status).bind(date).bind(NOW).bind(NOW).execute(&db.pool).await.is_err());
    }
    for (id, at) in [
        ("invalid", NOW),
        (
            "00000000-0000-4000-8000-000000000099",
            "2026-12-06T12:00:00Z",
        ),
        (
            "00000000-0000-4000-8000-000000000099",
            "2025-02-29T12:00:00.000Z",
        ),
    ] {
        assert!(sqlx::query("INSERT INTO companies(id,name,normalized_name,created_at,updated_at) VALUES(?,'Test','test',?,?)").bind(id).bind(at).bind(at).execute(&db.pool).await.is_err());
    }
    assert!(
        sqlx::query("UPDATE settings SET value_json='not-json' WHERE key='appearance.theme'")
            .execute(&db.pool)
            .await
            .is_err()
    );
    sqlx::query("UPDATE settings SET value_json='\"unknown\"' WHERE key='appearance.theme'")
        .execute(&db.pool)
        .await?;
    assert!(matches!(
        db.appearance().await,
        Err(RepositoryError::InvalidData(_))
    ));
    sqlx::query("DELETE FROM settings WHERE key='appearance.theme'")
        .execute(&db.pool)
        .await?;
    assert!(db.appearance().await.is_err());
    assert!(
        db.set_appearance(Appearance::Light, NOW.parse()?)
            .await
            .is_err()
    );
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn version_immutability_and_referenced_deletion_are_enforced() -> TestResult {
    let (_dir, _paths, db) = fixture().await?;
    let resume = EntityId::generate().to_string();
    let version = EntityId::generate().to_string();
    sqlx::query("INSERT INTO resumes(id,name,language,created_at,updated_at) VALUES(?,'CV synthétique','fr',?,?)").bind(&resume).bind(NOW).bind(NOW).execute(&db.pool).await?;
    sqlx::query("INSERT INTO resume_versions(id,resume_id,version_number,relative_path,original_name,sha256,size_bytes,created_at) VALUES(?,?,1,'resumes/synthetic/v1.pdf','synthetic.pdf',?,10,?)")
        .bind(&version).bind(&resume).bind("a".repeat(64)).bind(NOW).execute(&db.pool).await?;
    assert!(
        sqlx::query("UPDATE resume_versions SET original_name='changed' WHERE id=?")
            .bind(&version)
            .execute(&db.pool)
            .await
            .is_err()
    );
    let company = CompanyService::new(db.clone(), FixedClock(NOW.parse()?))
        .create("Entreprise synthétique")
        .await?;
    let application = ApplicationService::new(db.clone(), FixedClock(NOW.parse()?))
        .create(ApplicationDraft::new(
            company.id,
            CATEGORY.parse()?,
            "Poste",
        )?)
        .await?;
    sqlx::query("UPDATE applications SET resume_version_id=? WHERE id=?")
        .bind(&version)
        .bind(application.id().to_string())
        .execute(&db.pool)
        .await?;
    assert!(
        sqlx::query("DELETE FROM resume_versions WHERE id=?")
            .bind(&version)
            .execute(&db.pool)
            .await
            .is_err()
    );
    let result = db.delete_company(company.id).await;
    assert!(
        matches!(result, Err(RepositoryError::Reference)),
        "{result:?}"
    );
    let result = db.delete_category(CATEGORY.parse()?).await;
    assert!(
        matches!(result, Err(RepositoryError::Reference)),
        "{result:?}"
    );
    assert!(
        sqlx::query("UPDATE application_status_history SET new_status='accepted'")
            .execute(&db.pool)
            .await
            .is_err()
    );
    for path in [
        "../escape.pdf",
        "C:/escape.pdf",
        "resumes/../escape.pdf",
        "resumes\\escape.pdf",
    ] {
        assert!(sqlx::query("INSERT INTO resume_versions(id,resume_id,version_number,relative_path,original_name,sha256,size_bytes,created_at) VALUES(?,?,2,?,'test.pdf',?,10,?)")
            .bind(EntityId::generate().to_string()).bind(&resume).bind(path).bind("a".repeat(64)).bind(NOW).execute(&db.pool).await.is_err());
    }
    assert_eq!(
        sqlx::query_scalar::<_, String>("PRAGMA integrity_check")
            .fetch_one(&db.pool)
            .await?,
        "ok"
    );
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn scheduler_delivers_due_reminder_once_and_skips_future_ones() -> TestResult {
    use crate::scheduler::ReminderScheduler;
    use career_application::{ApplicationEditor, ReminderAdministration, ReminderEditor};
    use career_domain::ApplicationStatus;
    let (_dir, _paths, db) = fixture().await?;
    let company = CompanyService::new(db.clone(), FixedClock(NOW.parse()?))
        .create("Entreprise synthétique")
        .await?;
    let applications = ApplicationService::new(db.clone(), FixedClock(NOW.parse()?));
    let app = applications
        .create(
            ApplicationDraft::new(company.id, CATEGORY.parse()?, "Poste A")?
                .with_status(ApplicationStatus::Applied, Some("2026-12-06".parse()?))?,
        )
        .await?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let scheduler = ReminderScheduler::new(db.clone(), FixedClock(NOW.parse()?), tx)
        .with_options(std::time::Duration::from_secs(60), 3);
    // Avant l'échéance (J+7) : rien à livrer.
    assert_eq!(
        scheduler
            .poll_once_at("2026-12-13T11:59:59.000Z".parse()?)
            .await?,
        0
    );
    assert!(rx.try_recv().is_err());
    // À l'échéance exacte : un rappel livré, persisté comme delivered.
    let due: UtcInstant = "2026-12-13T12:00:00.000Z".parse()?;
    assert_eq!(scheduler.poll_once_at(due).await?, 1);
    let delivered = rx.try_recv()?;
    assert_eq!(delivered.application_id, app.id());
    let (status, delivered_at): (String, Option<String>) =
        sqlx::query_as("SELECT delivery_status,delivered_at FROM reminders WHERE application_id=?")
            .bind(app.id().to_string())
            .fetch_one(&db.pool)
            .await?;
    assert_eq!(status, "delivered");
    assert_eq!(delivered_at.as_deref(), Some("2026-12-13T12:00:00.000Z"));
    // Re-poll : rien de nouveau (dédup par état de livraison).
    assert_eq!(scheduler.poll_once_at(due).await?, 0);
    assert!(rx.try_recv().is_err());
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn scheduler_leases_are_exclusive_and_expired_leases_are_reclaimed_with_bounded_retries()
-> TestResult {
    use career_application::{ApplicationEditor, ReminderAdministration};
    use career_domain::ApplicationStatus;
    let (_dir, _paths, db) = fixture().await?;
    let company = CompanyService::new(db.clone(), FixedClock(NOW.parse()?))
        .create("Entreprise synthétique")
        .await?;
    let applications = ApplicationService::new(db.clone(), FixedClock(NOW.parse()?));
    let app = applications
        .create(
            ApplicationDraft::new(company.id, CATEGORY.parse()?, "Poste A")?
                .with_status(ApplicationStatus::Applied, Some("2026-12-06".parse()?))?,
        )
        .await?;
    let due: UtcInstant = "2026-12-13T12:00:00.000Z".parse()?;
    // Premier claim : le rappel est verrouillé (lease 60 s, tentative 1).
    let claimed = db.claim_due_reminders(due, 60_000, 3).await?;
    assert_eq!(claimed.len(), 1);
    let (status, lease, attempts): (String, Option<String>, i64) = sqlx::query_as(
        "SELECT delivery_status,lease_until,attempt_count FROM reminders WHERE application_id=?",
    )
    .bind(app.id().to_string())
    .fetch_one(&db.pool)
    .await?;
    assert_eq!(status, "in_flight");
    assert_eq!(lease.as_deref(), Some("2026-12-13T12:01:00.000Z"));
    assert_eq!(attempts, 1);
    // Claim immédiat : aucun doublon tant que le lease est actif.
    assert!(db.claim_due_reminders(due, 60_000, 3).await?.is_empty());
    // Crash simulé : le lease expire, le rappel est re-claimé (tentative 2).
    let after: UtcInstant = "2026-12-13T12:01:01.000Z".parse()?;
    let reclaimed = db.claim_due_reminders(after, 60_000, 3).await?;
    assert_eq!(reclaimed.len(), 1);
    assert_eq!(reclaimed[0].id, claimed[0].id);
    // Retry borné : la tentative 2 repasse à pending, la 3ᵉ épuise le budget → failed.
    db.mark_delivery_failed(claimed[0].id, after, 3).await?;
    let third = db.claim_due_reminders(after, 60_000, 3).await?;
    assert_eq!(third.len(), 1);
    db.mark_delivery_failed(third[0].id, after, 3).await?;
    let (status,): (String,) =
        sqlx::query_as("SELECT delivery_status FROM reminders WHERE application_id=?")
            .bind(app.id().to_string())
            .fetch_one(&db.pool)
            .await?;
    assert_eq!(status, "failed");
    assert!(db.claim_due_reminders(after, 60_000, 3).await?.is_empty());
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn scheduler_concurrent_claims_are_disjoint_and_reopen_keeps_delivery_state() -> TestResult {
    use crate::scheduler::ReminderScheduler;
    use career_application::{ApplicationEditor, ReminderAdministration};
    use career_domain::ApplicationStatus;
    let (_dir, paths, db) = fixture().await?;
    let company = CompanyService::new(db.clone(), FixedClock(NOW.parse()?))
        .create("Entreprise synthétique")
        .await?;
    let applications = ApplicationService::new(db.clone(), FixedClock(NOW.parse()?));
    for title in ["Poste A", "Poste B", "Poste C"] {
        applications
            .create(
                ApplicationDraft::new(company.id, CATEGORY.parse()?, title)?
                    .with_status(ApplicationStatus::Applied, Some("2026-12-06".parse()?))?,
            )
            .await?;
    }
    let due: UtcInstant = "2026-12-13T12:00:00.000Z".parse()?;
    // Concurrence : deux claims simultanés se répartissent les rappels sans doublon.
    let (first, second) = tokio::join!(
        db.claim_due_reminders(due, 60_000, 3),
        db.claim_due_reminders(due, 60_000, 3)
    );
    let first = first?;
    let second = second?;
    let mut all: Vec<EntityId> = first.iter().chain(second.iter()).map(|r| r.id).collect();
    all.sort_by_key(|id| id.to_string());
    all.dedup();
    assert_eq!(all.len(), 3);
    assert_eq!(first.len() + second.len(), 3);
    db.close().await;
    // Redémarrage : la base est rouverte, les leases expirés sont repris (rattrapage).
    let reopened = Database::open(&paths).await?;
    let after: UtcInstant = "2026-12-13T12:01:00.000Z".parse()?;
    let reclaimed = reopened.claim_due_reminders(after, 60_000, 3).await?;
    assert_eq!(reclaimed.len(), 3);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let scheduler = ReminderScheduler::new(reopened.clone(), FixedClock(after), tx);
    // Déjà verrouillés par le claim ci-dessus : rien à livrer tant que le lease est actif.
    assert_eq!(scheduler.poll_once_at(after).await?, 0);
    // Leases expirés : rattrapage complet au poll suivant.
    let later: UtcInstant = "2026-12-13T12:02:01.000Z".parse()?;
    assert_eq!(scheduler.poll_once_at(later).await?, 3);
    reopened.close().await;
    Ok(())
}

#[tokio::test]
async fn scheduler_catches_up_across_dst_and_snooze_postpones_delivery() -> TestResult {
    use crate::scheduler::ReminderScheduler;
    use career_application::{ApplicationEditor, ReminderAdministration, ReminderEditor};
    use career_domain::ApplicationStatus;
    let (_dir, _paths, db) = fixture().await?;
    let company = CompanyService::new(db.clone(), FixedClock(NOW.parse()?))
        .create("Entreprise synthétique")
        .await?;
    let applications = ApplicationService::new(db.clone(), FixedClock(NOW.parse()?));
    let app = applications
        .create(
            ApplicationDraft::new(company.id, CATEGORY.parse()?, "Poste A")?
                .with_status(ApplicationStatus::Applied, Some("2026-12-06".parse()?))?,
        )
        .await?;
    let reminders = ReminderEditor::new(db.clone(), FixedClock(NOW.parse()?));
    // Rappel manuel à l'approche du changement d'heure de Paris (2026-03-29 01:00 UTC).
    let manual = reminders
        .add_manual(
            app.id(),
            "Vérifier l'offre".into(),
            "2026-03-29T00:30:00.000Z".parse()?,
        )
        .await?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let scheduler = ReminderScheduler::new(db.clone(), FixedClock(NOW.parse()?), tx);
    // Rattrapage après veille : échéance passée pendant l'arrêt, livrée au premier poll.
    let after_dst: UtcInstant = "2026-03-29T01:30:00.000Z".parse()?;
    assert_eq!(scheduler.poll_once_at(after_dst).await?, 1);
    assert_eq!(rx.try_recv()?.id, manual.id);
    // Snooze : un rappel manuel reporté à +1 h n'est livré qu'à la nouvelle échéance.
    let snoozed = reminders
        .add_manual(app.id(), "Appeler".into(), NOW.parse()?)
        .await?;
    let in_one_hour: UtcInstant = "2026-12-06T13:00:00.000Z".parse()?;
    reminders.snooze(snoozed.id, in_one_hour).await?;
    assert_eq!(scheduler.poll_once_at(NOW.parse()?).await?, 0);
    assert_eq!(scheduler.poll_once_at(in_one_hour).await?, 1);
    assert_eq!(rx.try_recv()?.id, snoozed.id);
    // Après livraison, le lease est libéré.
    let (status, lease): (String, Option<String>) =
        sqlx::query_as("SELECT delivery_status,lease_until FROM reminders WHERE id=?")
            .bind(snoozed.id.to_string())
            .fetch_one(&db.pool)
            .await?;
    assert_eq!(status, "delivered");
    assert_eq!(lease, None);
    db.close().await;
    Ok(())
}
