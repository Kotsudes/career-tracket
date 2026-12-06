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
