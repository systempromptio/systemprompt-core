//! A repository checkout: the shallow clone into the workspace and the copy
//! of its `.git` the instance keeps as `base`.
//!
//! Both run on the host before the role starts, outside its sandbox and
//! cgroup, so each is bounded by the node's [`CheckoutLimits`]: a clone still
//! running at the timeout, or whose workspace grows past the size bound, is
//! killed, and a copy that would pass either bound stops; the session then
//! fails with `CheckoutTimedOut` or `CheckoutTooLarge`. A git older than 2.37
//! cannot pin the clone to the vetted address and is refused (`GitTooOld`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use systemprompt_models::sessions::RepositoryCheckout;
use tokio::time::Instant;

use super::super::config::CheckoutLimits;
use super::super::error::RemoteStartError;
use super::{GIT_DIR, SessionDirs, VettedRepository, git};

const SIZE_POLL: Duration = Duration::from_millis(250);
const RESOLVE_PIN_GIT: (u32, u32) = (2, 37);

fn git_version(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.split_whitespace().nth(2)?.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

#[must_use]
pub fn resolve_pin_supported(version: &str) -> bool {
    git_version(version).is_some_and(|found| found >= RESOLVE_PIN_GIT)
}

// Why: older git ignores http.curloptResolve, so its clone resolves the host
// again and the address vetting no longer binds it.
async fn require_resolve_pin(dir: &Path) -> Result<(), RemoteStartError> {
    let output = git(dir).arg("--version").output().await?;
    let found = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if output.status.success() && resolve_pin_supported(&found) {
        Ok(())
    } else {
        Err(RemoteStartError::GitTooOld { found })
    }
}

const fn timed_out(limits: &CheckoutLimits) -> RemoteStartError {
    RemoteStartError::CheckoutTimedOut {
        seconds: limits.timeout.as_secs(),
    }
}

const fn too_large(limits: &CheckoutLimits) -> RemoteStartError {
    RemoteStartError::CheckoutTooLarge {
        limit_bytes: limits.max_bytes,
    }
}

fn tree_size(path: &Path) -> std::io::Result<u64> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    if !meta.is_dir() {
        return Ok(meta.len());
    }
    let mut total = 0_u64;
    for entry in std::fs::read_dir(path)? {
        total = total.saturating_add(tree_size(&entry?.path())?);
    }
    Ok(total)
}

async fn size_of(path: &Path) -> Result<u64, RemoteStartError> {
    let path = path.to_path_buf();
    Ok(tokio::task::spawn_blocking(move || tree_size(&path))
        .await
        .map_err(std::io::Error::other)??)
}

pub(super) async fn clone(
    dirs: &SessionDirs,
    checkout: &RepositoryCheckout,
    vetted: &VettedRepository,
    limits: &CheckoutLimits,
) -> Result<(), RemoteStartError> {
    require_resolve_pin(&dirs.root).await?;
    let mut child = git(&dirs.root)
        .args(["-c", &vetted.resolve_pin()])
        .args([
            "clone",
            "--depth",
            "1",
            "--no-recurse-submodules",
            "--branch",
            &checkout.git_ref,
            "--",
        ])
        .arg(&vetted.url)
        .arg(&dirs.workspace)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let deadline = Instant::now() + limits.timeout;
    let status = loop {
        if let Ok(status) = tokio::time::timeout(SIZE_POLL, child.wait()).await {
            break status?;
        }
        if Instant::now() >= deadline {
            return Err(timed_out(limits));
        }
        if size_of(&dirs.workspace).await? > limits.max_bytes {
            return Err(too_large(limits));
        }
    };
    if !status.success() {
        return Err(RemoteStartError::CheckoutFailed {
            status: status.to_string(),
        });
    }
    if size_of(&dirs.workspace).await? > limits.max_bytes {
        return Err(too_large(limits));
    }
    Ok(())
}

fn copy_tree(
    from: &Path,
    to: &Path,
    budget: &mut u64,
    deadline: std::time::Instant,
    limits: &CheckoutLimits,
) -> Result<(), RemoteStartError> {
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        if std::time::Instant::now() >= deadline {
            return Err(timed_out(limits));
        }
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target, budget, deadline, limits)?;
        } else if kind.is_file() {
            let len = entry.metadata()?.len();
            *budget = budget.checked_sub(len).ok_or_else(|| too_large(limits))?;
            std::fs::copy(entry.path(), &target)?;
        } else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "{} is neither a file nor a directory",
                    entry.path().display()
                ),
            )
            .into());
        }
    }
    Ok(())
}

pub async fn seal_base(
    dirs: &SessionDirs,
    limits: &CheckoutLimits,
) -> Result<(), RemoteStartError> {
    let from = dirs.workspace.join(GIT_DIR);
    let to = dirs.base.clone();
    let limits = *limits;
    let deadline = std::time::Instant::now() + limits.timeout;
    tokio::task::spawn_blocking(move || {
        let mut budget = limits.max_bytes;
        copy_tree(&from, &to, &mut budget, deadline, &limits)
    })
    .await
    .map_err(std::io::Error::other)?
}
