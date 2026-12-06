//! Composition root: all filesystem/SQLite work is dispatched to the dedicated runtime.
use anyhow::{Context as _, Result, bail};
use career_application::{
    Appearance, Clock, PreferencesRepository, RepositoryError, WorkspaceRepository,
    WorkspaceSummary,
};
use career_infrastructure::{
    clock::SystemClock,
    database::{Database, DatabaseError},
    storage::{StorageNamespace, StoragePaths, product_paths},
};
use std::{ffi::OsString, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Mutex;

#[derive(Default)]
pub(crate) struct Options {
    pub directory: Option<PathBuf>,
    pub check_storage: bool,
    pub verify_shell: bool,
    pub expect_load_error: bool,
}
impl Options {
    fn parse(arguments: impl Iterator<Item = OsString>) -> Result<Self> {
        let mut options = Self::default();
        let mut arguments = arguments;
        while let Some(argument) = arguments.next() {
            match argument.to_str().context("Argument non reconnu")? {
                "--data-dir" => {
                    if options.directory.is_some() {
                        bail!("--data-dir fourni deux fois");
                    }
                    options.directory = Some(
                        arguments
                            .next()
                            .filter(|v| !v.is_empty())
                            .context("--data-dir exige un chemin")?
                            .into(),
                    );
                }
                "--check-storage" => options.check_storage = true,
                "--verify-shell" => options.verify_shell = true,
                "--expect-load-error" => options.expect_load_error = true,
                _ => bail!("Argument inconnu ; les options POC appartiennent à career-tracker-poc"),
            }
        }
        if (options.check_storage || options.verify_shell) && options.directory.is_none() {
            bail!("Les contrôles exigent un --data-dir isolé");
        }
        if (options.check_storage && options.verify_shell)
            || (options.expect_load_error && !options.verify_shell)
        {
            bail!("Modes de contrôle incompatibles");
        }
        Ok(options)
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum LoadError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error(transparent)]
    Clock(#[from] career_application::ClockError),
}
pub(crate) struct Snapshot {
    pub appearance: Appearance,
    pub summary: WorkspaceSummary,
}
pub(crate) struct Services {
    paths: StoragePaths,
    database: Mutex<Option<Database>>,
}
impl Services {
    async fn database(&self) -> Result<Database, LoadError> {
        let mut owned = self.database.lock().await;
        if let Some(db) = owned.as_ref() {
            return Ok(db.clone());
        }
        let db = Database::open(&self.paths).await?;
        *owned = Some(db.clone());
        Ok(db)
    }
    pub async fn load(&self) -> Result<Snapshot, LoadError> {
        let db = self.database().await?;
        Ok(Snapshot {
            appearance: db.appearance().await?,
            summary: db.summary().await?,
        })
    }
    pub async fn set_appearance(&self, value: Appearance) -> Result<(), LoadError> {
        self.database()
            .await?
            .set_appearance(value, SystemClock.now()?)
            .await?;
        Ok(())
    }
    async fn close(&self) {
        if let Some(db) = self.database.lock().await.take() {
            db.close().await;
        }
    }
}
pub(crate) fn run() -> Result<()> {
    let options = Options::parse(std::env::args_os().skip(1))?;
    let paths = match options.directory.clone() {
        Some(root) => StoragePaths::new(root, StorageNamespace::Product),
        None => product_paths()?,
    };
    let services = Arc::new(Services {
        paths,
        database: Mutex::new(None),
    });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let result = if options.check_storage {
        runtime.block_on(async {
            let snapshot = services.load().await?;
            println!(
                "Product storage ready; theme={}; applications={}",
                snapshot.appearance.as_str(),
                snapshot.summary.applications
            );
            Ok(())
        })
    } else {
        crate::shell::run(services.clone(), runtime.handle().clone(), options)
    };
    runtime.block_on(services.close());
    runtime.shutdown_timeout(Duration::from_secs(2));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &[&str]) -> Result<Options> {
        Options::parse(args.iter().map(OsString::from))
    }
    #[test]
    fn product_cli_never_silently_accepts_poc_modes() {
        for args in [
            &["--self-check"][..],
            &["--reminder"],
            &["--autostart-enable"],
            &["--verify-shell"],
            &["--data-dir"],
            &["--expect-load-error"],
            &["--data-dir", "x", "--check-storage", "--verify-shell"],
        ] {
            assert!(parse(args).is_err());
        }
        assert!(parse(&[]).is_ok());
        assert!(parse(&["--data-dir", "isolated spaces", "--check-storage"]).is_ok());
    }
}
