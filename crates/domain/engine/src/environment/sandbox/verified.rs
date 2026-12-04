//! Whether this process is confined, asked of the kernel.
//!
//! The marker variable a launch sets is only a hint: any process can set it,
//! and no-new-privileges alone is set by container runtimes and service
//! managers too. A process is confined when the kernel says so: on Linux, no
//! new privileges, a system-call filter in force, a network namespace whose
//! only interface is loopback, and Landlock refusing a write to the probe
//! directory its launcher made outside every writable root of the policy.
//! The launcher names that directory in [`PROBE`] ([`probe_variable`]); a
//! process without one is never confirmed. Where no backend exists nothing
//! is confirmed.
//!
//! [`spawn_environment`] is the environment the engine's own servers and
//! formatters spawn through outside a sandboxed session: the host, except
//! that a process carrying the marker spawns nothing until the kernel
//! confirms the confinement, so a session recorded confined never starts one
//! from a process that only claims to be.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_models::sessions::{
    ExecutionMode, ModeUnavailable, NetworkDestination, PathAccess,
};
use tokio::process::Child;

use super::platform;
use crate::environment::contract::{DirEntry, ExecutionEnvironment, FileMetadata, ProcessSpec};
use crate::environment::error::EnvironmentError;
use crate::environment::host::{self, HostEnvironment, SharedEnvironment};
use crate::environment::policy::SandboxPolicy;

// Why: The variable naming the probe directory a launched process verifies
// with.
pub const PROBE: &str = "SYSTEMPROMPT_SANDBOX_PROBE";

/// Why the kernel does not confirm this process is confined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum Unverified {
    #[error("this system has no sandbox backend that could confirm a confinement")]
    NoBackend,
    #[error("the kernel does not report no-new-privileges for this process")]
    NoNewPrivileges,
    #[error("the kernel reports no system-call filter on this process")]
    NoSystemCallFilter,
    #[error("the network namespace has an interface other than loopback")]
    NetworkNotIsolated,
    #[error("the launcher named no probe directory this process owns")]
    NoProbe,
    #[error("the probe directory is inside a root the policy makes writable")]
    ProbeWritableByPolicy,
    #[error("a write outside the policy's writable roots was not refused")]
    FilesNotEnforced,
}

// Why: Confirms with the kernel that this process is confined at least as
// narrowly as `policy` says: nothing outside its writable roots can be
// written, and its only network is loopback.
pub fn verify(policy: &SandboxPolicy) -> Result<(), Unverified> {
    let writable: Vec<PathBuf> = policy
        .writable_roots
        .iter()
        .map(|root| host::settle(root.as_path()))
        .collect();
    platform::verify(&writable)
}

// Why: Whether the kernel confirms this process is confined by some policy.
#[must_use]
pub fn is_confined() -> bool {
    platform::verify(&[])
        .inspect_err(|reason| tracing::debug!(%reason, "the kernel does not confirm a confinement"))
        .is_ok()
}

// Why: The variable a launcher adds to a confined process so it can verify
// itself, naming `dir`, which is made if it does not exist. `dir` must be
// outside every writable root of the policy and owned by this user.
pub fn probe_variable(dir: &Path) -> std::io::Result<(OsString, OsString)> {
    std::fs::create_dir_all(dir)?;
    Ok((OsString::from(PROBE), host::settle(dir).into_os_string()))
}

#[must_use]
pub fn spawn_environment() -> SharedEnvironment {
    SharedEnvironment::new(Arc::new(Verified))
}

#[derive(Debug, Clone, Copy, Default)]
struct Verified;

#[async_trait]
impl ExecutionEnvironment for Verified {
    fn mode(&self) -> ExecutionMode {
        ExecutionMode::Unrestricted
    }

    fn resolve(&self, path: &Path, access: PathAccess) -> Result<PathBuf, EnvironmentError> {
        HostEnvironment.resolve(path, access)
    }

    fn spawn(&self, spec: &ProcessSpec) -> Result<Child, EnvironmentError> {
        if platform::is_confined() && !is_confined() {
            tracing::warn!(program = ?spec.program, "a process that claims to be confined is not, so nothing was started");
            return Err(EnvironmentError::Unavailable(
                ModeUnavailable::NoSandboxBackend,
            ));
        }
        HostEnvironment.spawn(spec)
    }

    fn connect(&self, destination: &NetworkDestination) -> Result<(), EnvironmentError> {
        HostEnvironment.connect(destination)
    }

    async fn read(&self, path: &Path) -> Result<Vec<u8>, EnvironmentError> {
        HostEnvironment.read(path).await
    }

    async fn write(&self, path: &Path, contents: &[u8]) -> Result<(), EnvironmentError> {
        HostEnvironment.write(path, contents).await
    }

    async fn create_dir_all(&self, path: &Path) -> Result<(), EnvironmentError> {
        HostEnvironment.create_dir_all(path).await
    }

    async fn remove(&self, path: &Path) -> Result<(), EnvironmentError> {
        HostEnvironment.remove(path).await
    }

    async fn metadata(&self, path: &Path) -> Result<FileMetadata, EnvironmentError> {
        HostEnvironment.metadata(path).await
    }

    async fn list_dir(&self, path: &Path) -> Result<Vec<DirEntry>, EnvironmentError> {
        HostEnvironment.list_dir(path).await
    }
}
