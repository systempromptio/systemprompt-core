//! One sandbox policy, enforced by whichever backend the platform has.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use systemprompt_models::sessions::NetworkDestination;

/// A path that is absolute. A sandbox root is never relative, so no root
/// can mean different directories depending on where the runtime started.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "PathBuf", into = "PathBuf")]
pub struct AbsolutePath(PathBuf);

/// The path given to [`AbsolutePath::try_new`] was relative.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not an absolute path: {}", .0.display())]
pub struct NotAbsolute(pub PathBuf);

impl AbsolutePath {
    pub fn try_new(path: impl Into<PathBuf>) -> Result<Self, NotAbsolute> {
        let path = path.into();
        if path.is_absolute() {
            Ok(Self(path))
        } else {
            Err(NotAbsolute(path))
        }
    }

    #[must_use]
    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

impl TryFrom<PathBuf> for AbsolutePath {
    type Error = NotAbsolute;

    fn try_from(path: PathBuf) -> Result<Self, Self::Error> {
        Self::try_new(path)
    }
}

impl From<AbsolutePath> for PathBuf {
    fn from(path: AbsolutePath) -> Self {
        path.0
    }
}

/// What a sandboxed session may read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "roots", rename_all = "snake_case")]
pub enum ReadScope {
    /// Everything the user can read.
    Everything,
    /// Only the named roots (the writable roots are always readable).
    Roots(Vec<AbsolutePath>),
}

/// Where a sandboxed session may connect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "destinations", rename_all = "snake_case")]
pub enum NetworkPolicy {
    /// No network at all.
    None,
    /// Only the listed destinations. The instance is on the list of every
    /// preset, so model calls and the session record still work.
    Allowlist(Vec<NetworkDestination>),
}

/// Bounds on the processes a session starts. `None` leaves a bound to the
/// backend's own default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessLimits {
    pub max_processes: Option<u32>,
    pub max_memory_bytes: Option<u64>,
    pub max_cpu_seconds: Option<u64>,
}

/// Which environment variables pass into the sandbox. Anything not named is
/// filtered out.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentPolicy {
    pub pass_through: Vec<String>,
}

/// The one policy type every backend enforces. Strength differs by backend;
/// the policy does not, and the conformance suite proves each backend
/// honours it. Widening adds one path or one destination for one session,
/// bounded by what the instance allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SandboxPolicy {
    pub writable_roots: Vec<AbsolutePath>,
    pub readable_roots: ReadScope,
    pub network: NetworkPolicy,
    pub process: ProcessLimits,
    pub environment: EnvironmentPolicy,
}

/// The common starting policies. Each writes only to the workspace and can
/// always reach the instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxPreset {
    /// Write the workspace, read everything, reach the instance only.
    Workspace,
    /// As `Workspace`, and reach the common package registries.
    WorkspaceWithRegistries,
}

/// The package registries `WorkspaceWithRegistries` admits, over HTTPS.
const PACKAGE_REGISTRIES: [&str; 9] = [
    "registry.npmjs.org",
    "registry.yarnpkg.com",
    "pypi.org",
    "files.pythonhosted.org",
    "crates.io",
    "index.crates.io",
    "static.crates.io",
    "proxy.golang.org",
    "repo.maven.apache.org",
];

/// Variables every preset passes through: what a shell and its tools need
/// to start, and nothing that carries a credential.
const BASE_ENVIRONMENT: [&str; 6] = ["PATH", "HOME", "LANG", "LC_ALL", "TERM", "TMPDIR"];

impl SandboxPolicy {
    /// The policy a preset names, over one workspace root, with the instance
    /// on the network allowlist.
    #[must_use]
    pub fn preset(
        preset: SandboxPreset,
        workspace: AbsolutePath,
        instance: NetworkDestination,
    ) -> Self {
        let mut destinations = vec![instance];
        if preset == SandboxPreset::WorkspaceWithRegistries {
            destinations.extend(PACKAGE_REGISTRIES.iter().map(|host| NetworkDestination {
                host: (*host).to_owned(),
                port: 443,
            }));
        }
        Self {
            writable_roots: vec![workspace],
            readable_roots: ReadScope::Everything,
            network: NetworkPolicy::Allowlist(destinations),
            process: ProcessLimits::default(),
            environment: EnvironmentPolicy {
                pass_through: BASE_ENVIRONMENT
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect(),
            },
        }
    }
}
