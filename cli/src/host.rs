use std::cell::{Ref, RefCell};
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::MetadataExt as _;

use sole_htmltopdf::{DocumentContext, HostError, RenderHost, Requester};

use crate::contracts::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalFiles {
    Denied,

    Allowed,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FileIdentity {
    #[cfg(unix)]
    Unix { device: u64, inode: u64 },
    #[cfg(windows)]
    Windows(same_file::Handle),
}

impl FileIdentity {
    pub(crate) fn from_file(file: &std::fs::File) -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            let metadata = file.metadata()?;
            Ok(Self::Unix {
                device: metadata.dev(),
                inode: metadata.ino(),
            })
        }
        #[cfg(windows)]
        {
            same_file::Handle::from_file(file.try_clone()?).map(Self::Windows)
        }
    }

    pub(crate) fn from_path(path: &Path) -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            let metadata = std::fs::metadata(path)?;
            Ok(Self::Unix {
                device: metadata.dev(),
                inode: metadata.ino(),
            })
        }
        #[cfg(windows)]
        {
            same_file::Handle::from_path(path).map(Self::Windows)
        }
    }
}

#[derive(Debug)]
enum IdentitySafety {
    Verified,
    Unverified { path: PathBuf, cause: String },
}

#[derive(Debug)]
pub(crate) struct NativeHost {
    source_directory: Option<PathBuf>,
    asset_root: Option<PathBuf>,
    local_files: LocalFiles,
    opened_inputs: RefCell<Vec<FileIdentity>>,
    identity_safety: RefCell<IdentitySafety>,
    primary_sources: BTreeSet<PathBuf>,
}

impl NativeHost {
    pub(crate) fn new(
        source_directory: Option<PathBuf>,
        asset_root: Option<PathBuf>,
        local_files: LocalFiles,
        primary_sources: Vec<PathBuf>,
    ) -> Self {
        Self {
            source_directory,
            asset_root,
            local_files,
            opened_inputs: RefCell::new(Vec::new()),
            identity_safety: RefCell::new(IdentitySafety::Verified),

            primary_sources: primary_sources.into_iter().collect(),
        }
    }

    #[must_use]
    pub(crate) fn opened_inputs(&self) -> Ref<'_, Vec<FileIdentity>> {
        self.opened_inputs.borrow()
    }

    #[must_use]
    pub(crate) fn identity_error(&self) -> Option<Error> {
        match &*self.identity_safety.borrow() {
            IdentitySafety::Verified => None,
            IdentitySafety::Unverified { path, cause } => Some(Error::PathIdentityUnreadable {
                path: path.clone(),

                cause: cause.clone(),
            }),
        }
    }

    #[must_use = "an opened resource can fail to read without losing ownership protection"]
    fn read_opened(
        &self,
        path: &Path,
        identity: std::io::Result<FileIdentity>,
        reader: impl Read,
        max_bytes: usize,
    ) -> std::io::Result<Vec<u8>> {
        self.retain_identity(path, identity)?;
        let mut buffer = Vec::new();
        reader
            .take(bounded_take(max_bytes))
            .read_to_end(&mut buffer)?;
        Ok(buffer)
    }

    #[must_use = "the host boundary failure must be handled"]
    fn retain_identity(
        &self,
        path: &Path,
        identity: std::io::Result<FileIdentity>,
    ) -> std::io::Result<()> {
        match identity {
            Ok(identity) => self.opened_inputs.borrow_mut().push(identity),
            Err(cause) => {
                let mut safety = self.identity_safety.borrow_mut();
                if matches!(*safety, IdentitySafety::Verified) {
                    *safety = IdentitySafety::Unverified {
                        path: path.to_path_buf(),
                        cause: cause.to_string(),
                    };
                }
                return Err(cause);
            }
        }
        Ok(())
    }

    fn confinement(&self) -> Option<&Path> {
        self.asset_root.as_deref().or_else(|| {
            (self.local_files == LocalFiles::Allowed)
                .then_some(self.source_directory.as_deref())
                .flatten()
        })
    }

    fn resolves_inside(&self, path: &Path) -> bool {
        let Some(base) = self.confinement() else {
            return false;
        };
        let (Ok(real), Ok(real_base)) = (path.canonicalize(), base.canonicalize()) else {
            return false;
        };
        real.starts_with(real_base)
    }

    #[must_use = "the host boundary failure must be handled"]
    fn selected_source(&self, source: &Path) -> Result<(), HostError> {
        if self.primary_sources.contains(source) {
            Ok(())
        } else {
            Err(HostError::Denied {
                path: source.display().to_string(),
            })
        }
    }

    #[must_use = "the host boundary failure must be handled"]
    #[allow(
        clippy::unused_self,
        reason = "filesystem operations belong to this host service"
    )]
    fn canonical_directory(&self, directory: &Path) -> Result<PathBuf, HostError> {
        let real = directory
            .canonicalize()
            .map_err(|cause| HostError::UnverifiableScope {
                path: directory.display().to_string(),
                detail: cause.to_string(),
            })?;
        if !real.is_dir() {
            return Err(HostError::UnverifiableScope {
                path: directory.display().to_string(),
                detail: "not a directory".to_owned(),
            });
        }
        Ok(real)
    }

    #[must_use = "the host boundary failure must be handled"]
    fn source_root(&self, source: &Path) -> Result<PathBuf, HostError> {
        let parent = source
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let real_parent = self.canonical_directory(parent)?;
        if let Some(root) = &self.asset_root {
            let real_root = self.canonical_directory(root)?;
            if !real_parent.starts_with(&real_root) {
                return Err(HostError::OutsideRoot {
                    path: source.display().to_string(),
                    root: real_root.display().to_string(),
                });
            }
            Ok(real_root)
        } else {
            Ok(real_parent)
        }
    }

    #[must_use = "the host boundary failure must be handled"]
    fn verify_opened_scope(&self, path: &Path, root: &Path) -> Result<(), HostError> {
        let real = path
            .canonicalize()
            .map_err(|cause| HostError::UnverifiableScope {
                path: path.display().to_string(),
                detail: cause.to_string(),
            })?;
        ensure_root(path, &real, root)?;
        let identity =
            FileIdentity::from_path(&real).map_err(|cause| HostError::UnverifiableScope {
                path: path.display().to_string(),
                detail: cause.to_string(),
            })?;

        if self.opened_inputs.borrow().last() != Some(&identity) {
            return Err(HostError::UnverifiableScope {
                path: path.display().to_string(),
                detail: "the named object changed after it was opened".to_owned(),
            });
        }
        Ok(())
    }

    #[must_use = "the host boundary failure must be handled"]
    #[allow(
        clippy::unused_self,
        reason = "filesystem operations belong to this host service"
    )]
    fn read_validated_bytes(
        &self,
        path: &Path,
        file: std::fs::File,
        max_bytes: usize,
    ) -> Result<Vec<u8>, HostError> {
        let mut bytes = Vec::new();
        file.take(bounded_take(max_bytes))
            .read_to_end(&mut bytes)
            .map_err(|cause| file_error(path, &cause))?;
        if bytes.len() > max_bytes {
            return Err(HostError::TooLarge {
                path: path.display().to_string(),
                limit: max_bytes,
            });
        }
        Ok(bytes)
    }
}

impl RenderHost for NativeHost {
    fn read_primary_document(&self, path: &Path, max_bytes: usize) -> Result<Vec<u8>, HostError> {
        self.selected_source(path)?;

        if let Some(root) = &self.asset_root {
            let _ = self.canonical_directory(root)?;
        }
        let file = std::fs::File::open(path).map_err(|cause| file_error(path, &cause))?;
        self.retain_identity(path, FileIdentity::from_file(&file))
            .map_err(|cause| HostError::UnverifiableScope {
                path: path.display().to_string(),
                detail: cause.to_string(),
            })?;

        let root = self.source_root(path)?;
        self.verify_opened_scope(path, &root)?;
        self.read_validated_bytes(path, file, max_bytes)
    }

    fn read_document_resource(
        &self,
        path: &Path,
        max_bytes: usize,
        context: DocumentContext<'_>,
    ) -> Result<Vec<u8>, HostError> {
        let root = match context {
            DocumentContext::File(source) => {
                self.selected_source(source)?;
                if self.asset_root.is_none() && self.local_files == LocalFiles::Denied {
                    return Err(HostError::AccessDisabled {
                        path: path.display().to_string(),
                    });
                }
                self.source_root(source)?
            }
            DocumentContext::Inline => {
                let Some(root) = &self.asset_root else {
                    return Err(HostError::AccessDisabled {
                        path: path.display().to_string(),
                    });
                };
                self.canonical_directory(root)?
            }

            _ => {
                return Err(HostError::Denied {
                    path: path.display().to_string(),
                });
            }
        };

        let real = path
            .canonicalize()
            .map_err(|cause| file_error(path, &cause))?;
        ensure_root(path, &real, &root)?;
        let file = std::fs::File::open(path).map_err(|cause| file_error(path, &cause))?;
        self.retain_identity(path, FileIdentity::from_file(&file))
            .map_err(|cause| HostError::UnverifiableScope {
                path: path.display().to_string(),
                detail: cause.to_string(),
            })?;
        self.verify_opened_scope(path, &root)?;
        self.read_validated_bytes(path, file, max_bytes)
    }

    #[allow(clippy::wildcard_enum_match_arm)]
    fn read_file(
        &self,
        path: &Path,
        max_bytes: usize,
        requester: Requester,
    ) -> Result<Vec<u8>, HostError> {
        let shown = path.display().to_string();

        if requester == Requester::Document {
            let Some(root) = self.confinement() else {
                return Err(HostError::AccessDisabled { path: shown });
            };
            if !self.resolves_inside(path) {
                return Err(HostError::OutsideRoot {
                    path: shown,
                    root: root.display().to_string(),
                });
            }
        }

        let read_bounded = || -> std::io::Result<Vec<u8>> {
            let file = std::fs::File::open(path)?;
            let identity = FileIdentity::from_file(&file);
            self.read_opened(path, identity, file, max_bytes)
        };

        let bytes = read_bounded().map_err(|cause| match cause.kind() {
            std::io::ErrorKind::NotFound => HostError::NotFound {
                path: shown.clone(),
            },

            _ => HostError::Unreadable {
                path: shown.clone(),
                detail: cause.to_string(),
            },
        })?;

        if bytes.len() > max_bytes {
            return Err(HostError::TooLarge {
                path: shown,
                limit: max_bytes,
            });
        }
        Ok(bytes)
    }
}

#[must_use = "a confinement failure must be retained"]
fn ensure_root(path: &Path, real: &Path, root: &Path) -> Result<(), HostError> {
    if real.starts_with(root) {
        Ok(())
    } else {
        Err(HostError::OutsideRoot {
            path: path.display().to_string(),
            root: root.display().to_string(),
        })
    }
}

#[must_use]
#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "foreign non-exhaustive ErrorKind retains all other OS causes as unreadable"
)]
fn file_error(path: &Path, cause: &std::io::Error) -> HostError {
    match cause.kind() {
        std::io::ErrorKind::NotFound => HostError::NotFound {
            path: path.display().to_string(),
        },

        _ => HostError::Unreadable {
            path: path.display().to_string(),
            detail: cause.to_string(),
        },
    }
}

fn bounded_take(limit: usize) -> u64 {
    u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1)
}
