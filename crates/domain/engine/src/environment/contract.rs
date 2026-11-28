//! The trait every effect a tool has goes through.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use systemprompt_models::sessions::{ExecutionMode, NetworkDestination, PathAccess};

use super::error::EnvironmentError;

/// A process to start: program, arguments, working directory and the
/// variables to set. The environment decides what else passes through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessSpec {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: Vec<(OsString, OsString)>,
}

/// What a path is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    File,
    Dir,
    Symlink,
}

/// What an environment reports about one path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileMetadata {
    pub kind: FileKind,
    pub len: u64,
}

/// One entry of a directory listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub path: PathBuf,
    pub kind: FileKind,
}

/// Every effect a tool has on the world: starting a process, reading and
/// writing files, resolving a path, reaching the network.
///
/// The loop is given exactly one per session and no tool knows its mode.
/// In `Sandboxed` the whole runtime also starts inside the backend, so a
/// code path that bypassed this trait would still be confined; the trait is
/// the contract, the backend is the enforcement. A denial is
/// [`EnvironmentError::Denied`] naming the widening that would allow it.
/// Tools take it as `&dyn ExecutionEnvironment`, so the mode is chosen once
/// per session rather than per call site.
#[async_trait]
pub trait ExecutionEnvironment: Send + Sync {
    fn mode(&self) -> ExecutionMode;

    fn resolve(&self, path: &Path, access: PathAccess) -> Result<PathBuf, EnvironmentError>;

    fn spawn(&self, spec: &ProcessSpec) -> Result<tokio::process::Child, EnvironmentError>;

    fn connect(&self, destination: &NetworkDestination) -> Result<(), EnvironmentError>;

    async fn read(&self, path: &Path) -> Result<Vec<u8>, EnvironmentError>;

    async fn write(&self, path: &Path, contents: &[u8]) -> Result<(), EnvironmentError>;

    async fn create_dir_all(&self, path: &Path) -> Result<(), EnvironmentError>;

    async fn remove(&self, path: &Path) -> Result<(), EnvironmentError>;

    async fn metadata(&self, path: &Path) -> Result<FileMetadata, EnvironmentError>;

    async fn list_dir(&self, path: &Path) -> Result<Vec<DirEntry>, EnvironmentError>;
}
