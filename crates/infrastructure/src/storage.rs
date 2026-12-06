//! Explicit storage namespaces prevent probes from opening product data.
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("Le dossier appartient à une autre application ou campagne de test")]
    NamespaceConflict,
    #[error("Impossible d'accéder au dossier de données")]
    Io(#[from] io::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageNamespace {
    Product,
    Phase0,
}

/// Owns paths only. Initialization is explicit and must run off the UI thread.
#[derive(Clone, Debug)]
pub struct StoragePaths {
    root: PathBuf,
    namespace: StorageNamespace,
}

impl StoragePaths {
    pub fn new(root: impl Into<PathBuf>, namespace: StorageNamespace) -> Self {
        Self {
            root: root.into(),
            namespace,
        }
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn namespace(&self) -> StorageNamespace {
        self.namespace
    }
    pub fn database(&self) -> PathBuf {
        match self.namespace {
            StorageNamespace::Product => self.root.join("data/career-tracker.sqlite"),
            StorageNamespace::Phase0 => self.root.join("phase0.sqlite"),
        }
    }
    pub fn initialize(&self) -> Result<(), StorageError> {
        let expected = match self.namespace {
            StorageNamespace::Product => b"CareerTracker\n".as_slice(),
            StorageNamespace::Phase0 => b"CareerTracker.Phase0\n".as_slice(),
        };
        // A probe must also refuse a child directory of a marked product root.
        for ancestor in self.root.ancestors().skip(1) {
            let marker = ancestor.join(".career-tracker-scope");
            match fs::read(marker) {
                Ok(contents) if contents != expected => {
                    return Err(StorageError::NamespaceConflict);
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        // Check legacy POC/product stores before writing even a namespace marker.
        let opposite = match self.namespace {
            StorageNamespace::Product => self.root.join("phase0.sqlite"),
            StorageNamespace::Phase0 => self.root.join("data/career-tracker.sqlite"),
        };
        if opposite.exists() {
            return Err(StorageError::NamespaceConflict);
        }
        fs::create_dir_all(&self.root)?;
        let marker = self.root.join(".career-tracker-scope");
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&marker)
        {
            Ok(mut file) => {
                file.write_all(expected)?;
                file.sync_all()?;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if fs::read(&marker)? != expected {
                    return Err(StorageError::NamespaceConflict);
                }
            }
            Err(error) => return Err(error.into()),
        }
        if self.namespace == StorageNamespace::Product {
            for name in ["data", "resumes", "attachments", "backups", "logs", "cache"] {
                fs::create_dir_all(self.root.join(name))?;
            }
        }
        Ok(())
    }
}

/// Resolves Windows' known folder, without reading a guessed environment path.
#[cfg(windows)]
pub fn product_paths() -> Result<StoragePaths, StorageError> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_LocalAppData, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath},
    };
    let mut pointer = std::ptr::null_mut();
    // SAFETY: the OS writes an allocated UTF-16 string to our valid out pointer.
    // It is read only after a successful HRESULT and freed once with the matching allocator.
    let result = unsafe {
        SHGetKnownFolderPath(
            &FOLDERID_LocalAppData,
            KF_FLAG_DONT_VERIFY as u32,
            std::ptr::null_mut(),
            &mut pointer,
        )
    };
    if result < 0 {
        return Err(io::Error::from_raw_os_error(result).into());
    }
    if pointer.is_null() {
        return Err(io::Error::other("Known folder returned no path").into());
    }
    // SAFETY: successful SHGetKnownFolderPath returns a NUL-terminated allocation.
    let path = unsafe {
        let mut length = 0;
        while *pointer.add(length) != 0 {
            length += 1;
        }
        let path = OsString::from_wide(std::slice::from_raw_parts(pointer, length));
        CoTaskMemFree(pointer.cast());
        path
    };
    Ok(StoragePaths::new(
        PathBuf::from(path).join("CareerTracker"),
        StorageNamespace::Product,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn namespaces_refuse_each_other_and_preserve_data() -> Result<(), Box<dyn std::error::Error>> {
        for namespace in [StorageNamespace::Product, StorageNamespace::Phase0] {
            let directory = tempfile::tempdir()?;
            let paths = StoragePaths::new(directory.path(), namespace);
            assert!(!paths.database().exists());
            paths.initialize()?;
            paths.initialize()?;
            fs::write(paths.database(), b"synthetic existing bytes")?;
            let other = if namespace == StorageNamespace::Product {
                StorageNamespace::Phase0
            } else {
                StorageNamespace::Product
            };
            assert!(matches!(
                StoragePaths::new(directory.path(), other).initialize(),
                Err(StorageError::NamespaceConflict)
            ));
            assert_eq!(fs::read(paths.database())?, b"synthetic existing bytes");
            assert!(matches!(
                StoragePaths::new(directory.path().join("nested"), other).initialize(),
                Err(StorageError::NamespaceConflict)
            ));
            assert!(!directory.path().join("nested").exists());
        }
        Ok(())
    }
    #[test]
    fn legacy_probe_is_never_migrated_into_product() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        fs::write(directory.path().join("phase0.sqlite"), b"legacy")?;
        assert!(matches!(
            StoragePaths::new(directory.path(), StorageNamespace::Product).initialize(),
            Err(StorageError::NamespaceConflict)
        ));
        assert!(!directory.path().join(".career-tracker-scope").exists());
        Ok(())
    }
    #[cfg(windows)]
    #[test]
    fn known_folder_resolution_is_absolute_and_does_not_initialize() -> Result<(), StorageError> {
        let paths = product_paths()?;
        assert!(paths.root().is_absolute());
        assert!(paths.root().ends_with("CareerTracker"));
        Ok(())
    }
}

/// Versioned document store under `<root>/resumes`; imports are temp-file + rename, never in place.
#[derive(Clone, Debug)]
pub struct FileStore {
    root: PathBuf,
}

impl FileStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
    pub fn stored_path(&self, relative_path: &str) -> PathBuf {
        self.root.join(relative_path)
    }
}

impl career_application::DocumentStore for FileStore {
    async fn import_atomic(
        &self,
        source: &Path,
        relative_path: &str,
        max_bytes: u64,
    ) -> Result<career_application::ImportReceipt, career_application::DocumentError> {
        use career_application::DocumentError;
        use sha2::{Digest, Sha256};
        if !career_domain::is_valid_relative_path(relative_path) {
            return Err(DocumentError::UnsafePath);
        }
        let metadata = match fs::metadata(source) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(DocumentError::NotFound(source.display().to_string()));
            }
            Err(error) => return Err(DocumentError::Io(error.to_string())),
        };
        if !metadata.is_file() {
            return Err(DocumentError::NotFound(source.display().to_string()));
        }
        if metadata.len() == 0 {
            return Err(DocumentError::Io("Le fichier source est vide".into()));
        }
        if metadata.len() > max_bytes {
            return Err(DocumentError::TooLarge { limit: max_bytes });
        }
        let destination = self.stored_path(relative_path);
        let parent = destination
            .parent()
            .ok_or(DocumentError::UnsafePath)?
            .to_path_buf();
        fs::create_dir_all(&parent).map_err(|error| DocumentError::Io(error.to_string()))?;
        // Temp file in the same directory so the rename stays on one filesystem.
        let mut temp = tempfile::NamedTempFile::new_in(&parent)
            .map_err(|error| DocumentError::Io(error.to_string()))?;
        let mut source_file =
            fs::File::open(source).map_err(|error| DocumentError::Io(error.to_string()))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        let mut total = 0u64;
        loop {
            let read = std::io::Read::read(&mut source_file, &mut buffer)
                .map_err(|error| DocumentError::Io(error.to_string()))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            temp.as_file_mut()
                .write_all(&buffer[..read])
                .map_err(|error| DocumentError::Io(error.to_string()))?;
            total += read as u64;
        }
        let sha256 = format!("{:x}", hasher.finalize());
        temp.as_file_mut()
            .sync_all()
            .map_err(|error| DocumentError::Io(error.to_string()))?;
        if let Err(error) = temp.persist(&destination) {
            let _ = fs::remove_file(error.file.path());
            return Err(DocumentError::Io(error.error.to_string()));
        }
        Ok(career_application::ImportReceipt {
            sha256,
            size_bytes: total,
        })
    }
    async fn remove(&self, relative_path: &str) -> Result<(), career_application::DocumentError> {
        use career_application::DocumentError;
        if !career_domain::is_valid_relative_path(relative_path) {
            return Err(DocumentError::UnsafePath);
        }
        match fs::remove_file(self.stored_path(relative_path)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(DocumentError::Io(error.to_string())),
        }
    }
    async fn copy_out(
        &self,
        relative_path: &str,
        original_name: &str,
        dest_dir: &Path,
    ) -> Result<PathBuf, career_application::DocumentError> {
        use career_application::DocumentError;
        if !career_domain::is_valid_relative_path(relative_path) {
            return Err(DocumentError::UnsafePath);
        }
        // Only a plain file name is accepted as destination; no separators, no traversal.
        let name = original_name
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(original_name);
        if name.is_empty() || name != original_name || name.contains("..") {
            return Err(DocumentError::UnsafePath);
        }
        let source = self.stored_path(relative_path);
        let bytes = fs::read(&source).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                DocumentError::NotFound(source.display().to_string())
            } else {
                DocumentError::Io(error.to_string())
            }
        })?;
        fs::create_dir_all(dest_dir).map_err(|error| DocumentError::Io(error.to_string()))?;
        let destination = dest_dir.join(name);
        // create_new refuses to clobber an existing export.
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    DocumentError::Io(format!(
                        "Le fichier existe déjà : {}",
                        destination.display()
                    ))
                } else {
                    DocumentError::Io(error.to_string())
                }
            })?;
        file.write_all(&bytes)
            .map_err(|error| DocumentError::Io(error.to_string()))?;
        file.sync_all()
            .map_err(|error| DocumentError::Io(error.to_string()))?;
        Ok(destination)
    }
}
