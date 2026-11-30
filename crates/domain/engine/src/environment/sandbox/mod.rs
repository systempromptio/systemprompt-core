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
//! [`launch`] must be called on a tokio runtime: the relays to the
//! allowlisted destinations run on it for as long as the returned process is
//! held. [`SandboxEnvironment::inside`] refuses a process [`launch`] did not
//! start, so an unconfined runtime never presents itself as a sandboxed one;
//! [`SandboxEnvironment::checking`] is the policy check alone, for the
//! launching side and tests. A path with a
//! `..` component is never under a root. [`verify`] asks the kernel whether
//! this process really is confined; the marker variable is only a hint.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod platform;
mod tool;
mod verified;

use std::path::{Component, Path, PathBuf};

use async_trait::async_trait;
use systemprompt_models::sessions::{
    AbsolutePath, ExecutionMode, ModeAvailability, ModeUnavailable, NetworkDestination, PathAccess,
    PolicyWidening,
};
use tokio::process::Child;

pub use self::platform::{CgroupLeaf, ConfinedProcess};
pub use self::tool::{ToolConfinement, forbid_inspection, launch_tool, tool_confinement_available};
pub use self::verified::{
    PROBE, Unverified, is_confined, probe_variable, spawn_environment, verify,
};
use super::contract::{DirEntry, ExecutionEnvironment, FileMetadata, ProcessSpec};
use super::error::{EnvironmentError, SandboxDenial};
use super::host::{self, HostEnvironment};
use super::policy::{NetworkPolicy, ReadScope, SandboxPolicy};

#[must_use]
pub fn availability() -> ModeAvailability {
    match platform::probe() {
        Ok(()) => ModeAvailability::Available,
        Err(reason) => ModeAvailability::Unavailable { reason },
    }
}

/// One property the backend enforces on a confined process.
///
/// `FileScope`: reads and writes are limited to the policy's roots, and only
/// the program file itself is readable, never its directory.
/// `NetworkNamespace`: the only network is loopback and the relays to
/// allowlisted destinations. `UnixSocketRefusal`: no unix-domain socket can
/// be created, so no pathname socket outside is reachable. `SignalScope`:
/// signals and abstract sockets reach only processes in the same domain.
/// `ProcessTree`: the tree's count, memory and CPU are bounded by a cgroup
/// leaf of its own, not by per-user limits shared with the server.
/// `ProcessIsolation`: no process outside the sandbox is visible in its
/// `/proc` or addressable by pid; it is reported, and no mode requires it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Guarantee {
    FileScope,
    NetworkNamespace,
    UnixSocketRefusal,
    SignalScope,
    ProcessTree,
    ProcessIsolation,
}

/// What this node's backend enforces, for a cgroup parent if one is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enforcement {
    pub enforced: Vec<Guarantee>,
}

impl Enforcement {
    #[must_use]
    pub fn missing(&self, required: &[Guarantee]) -> Vec<Guarantee> {
        required
            .iter()
            .copied()
            .filter(|guarantee| !self.enforced.contains(guarantee))
            .collect()
    }
}

pub const REMOTE_GUARANTEES: [Guarantee; 5] = [
    Guarantee::FileScope,
    Guarantee::NetworkNamespace,
    Guarantee::UnixSocketRefusal,
    Guarantee::SignalScope,
    Guarantee::ProcessTree,
];

#[must_use]
pub fn enforcement(cgroup_parent: Option<&Path>) -> Enforcement {
    Enforcement {
        enforced: platform::guarantees(cgroup_parent),
    }
}

pub fn cgroup_leaf(
    parent: &Path,
    name: &str,
    limits: super::policy::ProcessLimits,
) -> Result<CgroupLeaf, EnvironmentError> {
    platform::cgroup_leaf(parent, name, limits)
}

// Why: a leaf a stopped server left behind is found by name, its processes
// killed and the leaf removed; `Ok(false)` when there is none.
pub fn remove_cgroup_leaf(parent: &Path, name: &str) -> std::io::Result<bool> {
    platform::remove_cgroup_leaf(parent, name)
}

pub fn launch(
    policy: &SandboxPolicy,
    spec: &ProcessSpec,
) -> Result<ConfinedProcess, EnvironmentError> {
    platform::probe().map_err(EnvironmentError::Unavailable)?;
    platform::launch(policy, spec, None)
}

pub fn launch_in(
    policy: &SandboxPolicy,
    spec: &ProcessSpec,
    leaf: &CgroupLeaf,
) -> Result<ConfinedProcess, EnvironmentError> {
    platform::probe().map_err(EnvironmentError::Unavailable)?;
    platform::launch(policy, spec, Some(leaf))
}

/// The environment of a runtime that [`launch`] started.
///
/// Every effect is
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
    pub fn inside(policy: SandboxPolicy) -> Result<Self, EnvironmentError> {
        if !platform::is_confined() {
            return Err(EnvironmentError::Unavailable(
                ModeUnavailable::NoSandboxBackend,
            ));
        }
        Ok(Self::checking(policy))
    }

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

fn is_under(path: &Path, root: &Path) -> bool {
    !path.components().any(|c| c == Component::ParentDir) && path.starts_with(root)
}

const fn denied(needed: PolicyWidening) -> EnvironmentError {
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
