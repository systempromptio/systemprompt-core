//! Paths as the launcher checks them: absolute, with every symlink resolved,
//! and still resolving to themselves when the sandbox is built.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use crate::environment::{
    AbsolutePath, PolicyWidening, ReadScope, SandboxPolicy, WidenPolicyRequest, host,
};

use super::LaunchRefused;

pub(super) fn workspace(path: &Path) -> Result<AbsolutePath, LaunchRefused> {
    if !path.is_absolute() {
        return Err(LaunchRefused::RelativeWorkspace);
    }
    let settled = std::fs::canonicalize(path).map_err(|source| LaunchRefused::Workspace {
        path: path.to_path_buf(),
        source,
    })?;
    AbsolutePath::try_new(settled).map_err(|_relative| LaunchRefused::RelativeWorkspace)
}

pub(super) fn request(request: &WidenPolicyRequest) -> WidenPolicyRequest {
    let mut settled = request.clone();
    if let PolicyWidening::Path { path, .. } = &mut settled.widening
        && let Ok(resolved) = AbsolutePath::try_new(host::settle(path.as_path()))
    {
        *path = resolved;
    }
    settled
}

pub(super) fn path_of(request: &WidenPolicyRequest) -> Option<PathBuf> {
    match &request.widening {
        PolicyWidening::Path { path, .. } => Some(path.as_path().to_path_buf()),
        PolicyWidening::Destination(_) => None,
    }
}

// Why: Refuses a policy any of whose roots now resolves elsewhere than it is
// named: a symlink swapped in since it was settled.
pub(super) fn exact(policy: &SandboxPolicy) -> Result<(), LaunchRefused> {
    let named = match &policy.readable_roots {
        ReadScope::Everything => &[][..],
        ReadScope::Roots(roots) => roots.as_slice(),
    };
    for root in policy.writable_roots.iter().chain(named) {
        if host::settle(root.as_path()) != root.as_path() {
            return Err(LaunchRefused::Moved {
                root: root.as_path().to_path_buf(),
            });
        }
    }
    Ok(())
}
