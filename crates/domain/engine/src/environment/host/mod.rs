//! The host environment: every effect performed directly, as the user who
//! runs the engine. It serves `Unrestricted` and is the base every confining
//! environment delegates to once its policy has allowed an effect.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod platform;

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::{fmt, ops};

use async_trait::async_trait;
use systemprompt_models::sessions::{ExecutionMode, NetworkDestination, PathAccess};
use tokio::process::{Child, Command};

use super::contract::{DirEntry, ExecutionEnvironment, FileKind, FileMetadata, ProcessSpec};
use super::error::EnvironmentError;

/// Effects performed directly on the user's machine. Nothing is refused that
/// the user's own privileges allow; the permission rules still run before a
/// tool reaches this.
#[derive(Debug, Clone, Copy, Default)]
pub struct HostEnvironment;

impl HostEnvironment {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

/// The one environment a session's services share: its tools, language
/// servers, MCP servers and formatter. The default is the host, which is
/// what `Unrestricted` uses; a sandboxed runtime hands every service the
/// same [`super::SandboxEnvironment`]. Two handles are equal when they serve
/// the same mode.
#[derive(Clone)]
pub struct SharedEnvironment(Arc<dyn ExecutionEnvironment>);

impl SharedEnvironment {
    #[must_use]
    pub fn new(environment: Arc<dyn ExecutionEnvironment>) -> Self {
        Self(environment)
    }
}

impl Default for SharedEnvironment {
    fn default() -> Self {
        Self(Arc::new(HostEnvironment::new()))
    }
}

impl ops::Deref for SharedEnvironment {
    type Target = dyn ExecutionEnvironment;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl fmt::Debug for SharedEnvironment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SharedEnvironment")
            .field(&self.0.mode())
            .finish()
    }
}

impl PartialEq for SharedEnvironment {
    fn eq(&self, other: &Self) -> bool {
        self.0.mode() == other.0.mode()
    }
}

impl Eq for SharedEnvironment {}

/// `error` as the I/O error a caller that only speaks I/O reports. A
/// denial or an unavailable mode is kept whole inside it, so the typed
/// reason can still be read back with `get_ref` and `downcast_ref`.
#[must_use]
pub fn io_error(error: EnvironmentError) -> io::Error {
    match error {
        EnvironmentError::Io(error) => error,
        denied @ EnvironmentError::Denied(_) => {
            io::Error::new(io::ErrorKind::PermissionDenied, denied)
        },
        unavailable @ EnvironmentError::Unavailable(_) => {
            io::Error::new(io::ErrorKind::Unsupported, unavailable)
        },
    }
}

/// `path` with every existing prefix canonicalised and the missing tail
/// appended as written: where an effect on `path` would land once symlinks
/// are followed. A path none of whose prefixes exist is returned as given.
#[must_use]
pub fn settle(path: &Path) -> PathBuf {
    let mut existing: &Path = path;
    let mut rest: Vec<&OsStr> = Vec::new();
    loop {
        if let Ok(canonical) = dunce::canonicalize(existing) {
            let mut out = canonical;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name);
                existing = parent;
            },
            _ => return path.to_path_buf(),
        }
    }
}

/// The command a spec describes, with all three standard streams piped and
/// the child killed when its handle is dropped. A caller that has nothing to
/// write drops the child's stdin, which the child reads as end of input.
pub(in crate::environment) fn command(spec: &ProcessSpec) -> Command {
    let mut command = platform::command(&spec.program);
    command
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .envs(spec.env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

fn kind_of(file_type: std::fs::FileType) -> FileKind {
    if file_type.is_symlink() {
        FileKind::Symlink
    } else if file_type.is_dir() {
        FileKind::Dir
    } else {
        FileKind::File
    }
}

#[async_trait]
impl ExecutionEnvironment for HostEnvironment {
    fn mode(&self) -> ExecutionMode {
        ExecutionMode::Unrestricted
    }

    fn resolve(&self, path: &Path, _access: PathAccess) -> Result<PathBuf, EnvironmentError> {
        Ok(settle(path))
    }

    fn spawn(&self, spec: &ProcessSpec) -> Result<Child, EnvironmentError> {
        Ok(command(spec).spawn()?)
    }

    fn connect(&self, _destination: &NetworkDestination) -> Result<(), EnvironmentError> {
        Ok(())
    }

    async fn read(&self, path: &Path) -> Result<Vec<u8>, EnvironmentError> {
        Ok(tokio::fs::read(path).await?)
    }

    async fn write(&self, path: &Path, contents: &[u8]) -> Result<(), EnvironmentError> {
        Ok(tokio::fs::write(path, contents).await?)
    }

    async fn create_dir_all(&self, path: &Path) -> Result<(), EnvironmentError> {
        Ok(tokio::fs::create_dir_all(path).await?)
    }

    async fn remove(&self, path: &Path) -> Result<(), EnvironmentError> {
        let meta = tokio::fs::symlink_metadata(path).await?;
        if meta.is_dir() {
            Ok(tokio::fs::remove_dir(path).await?)
        } else {
            Ok(tokio::fs::remove_file(path).await?)
        }
    }

    async fn metadata(&self, path: &Path) -> Result<FileMetadata, EnvironmentError> {
        let meta = tokio::fs::metadata(path).await?;
        Ok(FileMetadata {
            kind: kind_of(meta.file_type()),
            len: meta.len(),
        })
    }

    async fn list_dir(&self, path: &Path) -> Result<Vec<DirEntry>, EnvironmentError> {
        let mut reader = tokio::fs::read_dir(path).await?;
        let mut entries = Vec::new();
        while let Some(entry) = reader.next_entry().await? {
            let kind = match entry.file_type().await {
                Ok(file_type) => kind_of(file_type),
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            entries.push(DirEntry {
                path: entry.path(),
                kind,
            });
        }
        Ok(entries)
    }
}
