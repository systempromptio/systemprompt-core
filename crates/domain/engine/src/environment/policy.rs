//! One sandbox policy, enforced by whichever backend the platform has.
//!
//! Widening is a pure function: it returns a new policy and leaves the old one
//! unchanged. A grant the policy already covers returns it unchanged; a grant
//! the ceiling does not cover is refused whatever a person approved. A write
//! grant lies under a `max_writable` root; a read grant lies inside the read
//! ceiling or under a `max_writable` root. A path with a `..` component is
//! never under anything, since it could leave a root while sharing its prefix.
//! The instance is on every preset's network allowlist, and the preset
//! pass-through variables carry no credential.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use systemprompt_models::sessions::{AbsolutePath, NetworkDestination, PathAccess, PolicyWidening};

/// What a sandboxed session may read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "roots", rename_all = "snake_case")]
pub enum ReadScope {
    Everything,
    Roots(Vec<AbsolutePath>),
}

/// Where a sandboxed session may connect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "destinations", rename_all = "snake_case")]
pub enum NetworkPolicy {
    None,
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
    Workspace,
    WorkspaceWithRegistries,
}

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

const BASE_ENVIRONMENT: [&str; 6] = ["PATH", "HOME", "LANG", "LC_ALL", "TERM", "TMPDIR"];

impl SandboxPolicy {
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

/// The most an instance lets any session's policy be widened to: the roots
/// a widening may write under, what it may read, and the destinations it may
/// reach. Configured by the instance; a person approving a widening cannot
/// go past it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstanceSandboxCeiling {
    pub max_writable: Vec<AbsolutePath>,
    pub max_readable: ReadScope,
    pub destinations: Vec<NetworkDestination>,
}

/// A widening the instance's ceiling does not allow. Nothing was added.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the widening exceeds the instance's sandbox ceiling: {widening:?}")]
pub struct Exceeds {
    pub widening: PolicyWidening,
}

fn is_under(path: &Path, root: &Path) -> bool {
    !path.components().any(|c| c == Component::ParentDir) && path.starts_with(root)
}

fn covered(path: &Path, roots: &[AbsolutePath]) -> bool {
    roots.iter().any(|root| is_under(path, root.as_path()))
}

impl SandboxPolicy {
    pub fn widen(
        &self,
        widening: &PolicyWidening,
        ceiling: &InstanceSandboxCeiling,
    ) -> Result<Self, Exceeds> {
        let exceeds = || Exceeds {
            widening: widening.clone(),
        };
        let mut widened = self.clone();
        match widening {
            PolicyWidening::Path {
                path,
                access: PathAccess::Write,
            } => {
                if !covered(path.as_path(), &ceiling.max_writable) {
                    return Err(exceeds());
                }
                if !covered(path.as_path(), &widened.writable_roots) {
                    widened.writable_roots.push(path.clone());
                }
            },
            PolicyWidening::Path {
                path,
                access: PathAccess::Read,
            } => {
                let allowed = covered(path.as_path(), &ceiling.max_writable)
                    || match &ceiling.max_readable {
                        ReadScope::Everything => !path
                            .as_path()
                            .components()
                            .any(|c| c == Component::ParentDir),
                        ReadScope::Roots(roots) => covered(path.as_path(), roots),
                    };
                if !allowed {
                    return Err(exceeds());
                }
                if let ReadScope::Roots(roots) = &mut widened.readable_roots {
                    if !covered(path.as_path(), roots)
                        && !covered(path.as_path(), &self.writable_roots)
                    {
                        roots.push(path.clone());
                    }
                }
            },
            PolicyWidening::Destination(destination) => {
                if !ceiling.destinations.contains(destination) {
                    return Err(exceeds());
                }
                match &mut widened.network {
                    NetworkPolicy::None => {
                        widened.network = NetworkPolicy::Allowlist(vec![destination.clone()]);
                    },
                    NetworkPolicy::Allowlist(list) => {
                        if !list.contains(destination) {
                            list.push(destination.clone());
                        }
                    },
                }
            },
        }
        Ok(widened)
    }
}
