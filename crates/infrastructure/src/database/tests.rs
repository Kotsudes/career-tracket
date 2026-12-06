use super::*;
use career_application::{
    Appearance, ApplicationRepository, ApplicationService, CatalogRepository, Clock, ClockError,
    CompanyService, PreferencesRepository, RepositoryError,
};
use career_domain::{ApplicationDraft, ApplicationStatus, EntityId, UtcInstant};
type TestResult = Result<(), Box<dyn std::error::Error>>;
const NOW: &str = "2026-12-06T12:00:00.000Z";
const CATEGORY: &str = "00000000-0000-4000-8000-000000000001";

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
    assert!(
        sqlx::query("DELETE FROM companies WHERE id=?")
            .bind(company.id.to_string())
            .execute(&db.pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM categories WHERE id=?")
            .bind(CATEGORY)
            .execute(&db.pool)
            .await
            .is_err()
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
