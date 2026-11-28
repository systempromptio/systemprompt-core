//! The sandbox: a session's [`SandboxPolicy`] enforced by the operating
//! system, for the whole runtime and everything it starts.
//!
//! Two halves. [`launch`] starts a process (the runtime's own headless role,
//! or any program) already confined: its files are limited by the policy's
//! roots, its network is a namespace of its own whose only ways out are
//! relays the launching process holds, one per allowlisted destination, and
//! its process limits and environment variables are the policy's. Inside that
//! process, [`SandboxEnvironment`] is the [`ExecutionEnvironment`] the loop is
//! given: it checks each effect against the same policy first, so a denial
//! comes back typed, naming the widening that would allow it, instead of as
//! an operating-system error.
//!
//! Where no backend exists, [`availability`] says so and both halves refuse
//! with [`ModeUnavailable::NoSandboxBackend`]. Nothing ever starts
//! unconfined in place of a sandbox.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod platform;

use std::path::{Component, Path, PathBuf};

use async_trait::async_trait;
use systemprompt_models::sessions::{
    AbsolutePath, ExecutionMode, ModeAvailability, ModeUnavailable, NetworkDestination, PathAccess,
    PolicyWidening,
};
use tokio::process::Child;

pub use self::platform::ConfinedProcess;
use super::contract::{DirEntry, ExecutionEnvironment, FileMetadata, ProcessSpec};
use super::error::{EnvironmentError, SandboxDenial};
use super::host::{self, HostEnvironment};
use super::policy::{NetworkPolicy, ReadScope, SandboxPolicy};

/// Whether this machine can start `Sandboxed`: a backend exists for the
/// platform and the kernel offers what it needs.
#[must_use]
pub fn availability() -> ModeAvailability {
    match platform::probe() {
        Ok(()) => ModeAvailability::Available,
        Err(reason) => ModeAvailability::Unavailable { reason },
    }
}

/// Start `spec` confined by `policy`. Must be called on a tokio runtime: the
/// relays to the allowlisted destinations run on it for as long as the
/// returned process is held.
pub fn launch(
    policy: &SandboxPolicy,
    spec: &ProcessSpec,
) -> Result<ConfinedProcess, EnvironmentError> {
    platform::probe().map_err(EnvironmentError::Unavailable)?;
    platform::launch(policy, spec)
}

/// The environment of a runtime that [`launch`] started. Every effect is
/// checked against the policy, then performed directly: the operating system
/// enforces the same policy underneath, so this check is what turns a refusal
/// into a typed [`SandboxDenial`].
#[derive(Debug, Clone)]
pub struct SandboxEnvironment {
    policy: SandboxPolicy,
    writable: Vec<PathBuf>,
    readable: Option<Vec<PathBuf>>,
    host: HostEnvironment,
}

impl SandboxEnvironment {
    /// The environment for this process, which must be running confined.
    /// A process that [`launch`] did not start is refused: an unconfined
    /// runtime never presents itself as a sandboxed one.
    pub fn inside(policy: SandboxPolicy) -> Result<Self, EnvironmentError> {
        if !platform::is_confined() {
            return Err(EnvironmentError::Unavailable(
                ModeUnavailable::NoSandboxBackend,
            ));
        }
        Ok(Self::checking(policy))
    }

    /// The policy check alone, without asking whether this process is
    /// confined. For the launching side and for tests of the check; a
    /// runtime serving a session uses [`Self::inside`].
    #[must_use]
    pub fn checking(policy: SandboxPolicy) -> Self {
        let settle_all =
            |roots: &[AbsolutePath]| roots.iter().map(|r| host::settle(r.as_path())).collect();
        let writable = settle_all(&policy.writable_roots);
        let readable = match &policy.readable_roots {
            ReadScope::Everything => None,
            ReadScope::Roots(roots) => Some(settle_all(roots)),
        };
        Self {
            policy,
            writable,
            readable,
            host: HostEnvironment::new(),
        }
    }

    #[must_use]
    pub const fn policy(&self) -> &SandboxPolicy {
        &self.policy
    }

    fn allows(&self, path: &Path, access: PathAccess) -> bool {
        let under = |roots: &[PathBuf]| roots.iter().any(|root| is_under(path, root));
        match access {
            PathAccess::Write => under(&self.writable),
            PathAccess::Read => under(&self.writable) || self.readable.as_deref().is_none_or(under),
        }
    }
}

/// True when `path` is `root` or lies under it; a `..` is never under
/// anything.
fn is_under(path: &Path, root: &Path) -> bool {
    !path.components().any(|c| c == Component::ParentDir) && path.starts_with(root)
}

fn denied(needed: PolicyWidening) -> EnvironmentError {
    EnvironmentError::Denied(SandboxDenial { needed })
}

#[async_trait]
impl ExecutionEnvironment for SandboxEnvironment {
    fn mode(&self) -> ExecutionMode {
        ExecutionMode::Sandboxed
    }

    fn resolve(&self, path: &Path, access: PathAccess) -> Result<PathBuf, EnvironmentError> {
        let settled = host::settle(path);
        if self.allows(&settled, access) {
            return Ok(settled);
        }
        let path = AbsolutePath::try_new(settled).map_err(|not| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("{} is not an absolute path", not.0.display()),
            )
        })?;
        Err(denied(PolicyWidening::Path { path, access }))
    }

    fn spawn(&self, spec: &ProcessSpec) -> Result<Child, EnvironmentError> {
        let cwd = self.resolve(&spec.cwd, PathAccess::Read)?;
        let mut command = host::command(spec);
        command.current_dir(cwd).env_clear();
        for name in &self.policy.environment.pass_through {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command.envs(spec.env.iter().map(|(name, value)| (name, value)));
        Ok(command.spawn()?)
    }

    fn connect(&self, destination: &NetworkDestination) -> Result<(), EnvironmentError> {
        match &self.policy.network {
            NetworkPolicy::Allowlist(list) if list.contains(destination) => Ok(()),
            NetworkPolicy::Allowlist(_) | NetworkPolicy::None => {
                Err(denied(PolicyWidening::Destination(destination.clone())))
            },
        }
    }

    async fn read(&self, path: &Path) -> Result<Vec<u8>, EnvironmentError> {
        let path = self.resolve(path, PathAccess::Read)?;
        self.host.read(&path).await
    }

    async fn write(&self, path: &Path, contents: &[u8]) -> Result<(), EnvironmentError> {
        let path = self.resolve(path, PathAccess::Write)?;
        self.host.write(&path, contents).await
    }

    async fn create_dir_all(&self, path: &Path) -> Result<(), EnvironmentError> {
        let path = self.resolve(path, PathAccess::Write)?;
        self.host.create_dir_all(&path).await
    }

    async fn remove(&self, path: &Path) -> Result<(), EnvironmentError> {
        let path = self.resolve(path, PathAccess::Write)?;
        self.host.remove(&path).await
    }

    async fn metadata(&self, path: &Path) -> Result<FileMetadata, EnvironmentError> {
        let path = self.resolve(path, PathAccess::Read)?;
        self.host.metadata(&path).await
    }

    async fn list_dir(&self, path: &Path) -> Result<Vec<DirEntry>, EnvironmentError> {
        let path = self.resolve(path, PathAccess::Read)?;
        self.host.list_dir(&path).await
    }
}
