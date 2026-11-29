//! A repository checkout: the shallow clone into the workspace and the copy
//! of its `.git` the instance keeps as `base`.
//!
//! Both run on the host before the role starts, outside its sandbox and
//! cgroup, so each is bounded by the node's [`CheckoutLimits`]. The clone
//! leads a process group of its own ([`run_bounded`], whose size bound is
//! measured on the directory it is given): when it is still
//! running at the timeout, or its workspace grows past the size bound, the
//! whole group is killed (the helpers git starts, `git-remote-https` and
//! `index-pack`, with it) and waited for before the error is returned, so
//! nothing still writes into the tree the caller then removes. The copy
//! checks both bounds between entries and between the chunks of each file.
//! The session then fails with `CheckoutTimedOut` or `CheckoutTooLarge`. The
//! clone also runs inside a cgroup leaf of its own ([`CheckoutLeaf`]): the
//! shell that starts git moves itself into the leaf first, so every process
//! git starts is born there, and the leaf is killed and emptied when the
//! clone ends whatever its outcome; a helper that calls `setsid` leaves the
//! process group but not the leaf. A
//! git older than 2.37 cannot pin the clone to the vetted address and is
//! refused (`GitTooOld`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use systemprompt_models::sessions::RepositoryCheckout;
use tokio::process::Command;
use tokio::time::Instant;

use super::super::config::CheckoutLimits;
use super::super::error::RemoteStartError;
use super::leaf::CheckoutLeaf;
use super::{GIT_DIR, SessionDirs, VettedRepository, git};
use crate::execute::{KillGuard, place_in_own_process_group};

const SIZE_POLL: Duration = Duration::from_millis(250);
const GROUP_GONE: Duration = Duration::from_secs(5);
const COPY_CHUNK: usize = 1024 * 1024;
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

// Why: the walk keeps its own stack, so a tree nested deeper than a thread's
// stack (one a role can write) is measured rather than overflowing; an entry
// removed while it is walked counts as empty.
pub(super) fn tree_size(path: &Path) -> std::io::Result<u64> {
    let mut total = 0u64;
    let mut pending = vec![path.to_path_buf()];
    while let Some(next) = pending.pop() {
        let meta = match std::fs::symlink_metadata(&next) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if !meta.is_dir() {
            total = total.saturating_add(meta.len());
            continue;
        }
        let entries = match std::fs::read_dir(&next) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries {
            pending.push(entry?.path());
        }
    }
    Ok(total)
}

async fn size_of(path: &Path) -> Result<u64, RemoteStartError> {
    let path = path.to_path_buf();
    Ok(tokio::task::spawn_blocking(move || tree_size(&path))
        .await
        .map_err(std::io::Error::other)??)
}

pub async fn run_bounded(
    mut command: Command,
    watched: &Path,
    limits: &CheckoutLimits,
) -> Result<ExitStatus, RemoteStartError> {
    place_in_own_process_group(command.as_std_mut());
    let mut child = command.spawn()?;
    let group = KillGuard::of(&child);
    let deadline = Instant::now() + limits.timeout;
    let overrun = loop {
        if let Ok(status) = tokio::time::timeout(SIZE_POLL, child.wait()).await {
            return Ok(status?);
        }
        if Instant::now() >= deadline {
            break timed_out(limits);
        }
        match size_of(watched).await {
            Ok(size) if size > limits.max_bytes => break too_large(limits),
            Ok(_) => {},
            Err(error) => break error,
        }
    };
    group.kill_group();
    if let Err(error) = child.wait().await {
        tracing::warn!(%error, "a killed checkout was not waited for");
    }
    group.wait_gone(GROUP_GONE).await;
    Err(overrun)
}

pub(super) async fn clone(
    dirs: &SessionDirs,
    checkout: &RepositoryCheckout,
    vetted: &VettedRepository,
    limits: &CheckoutLimits,
    leaf: &CheckoutLeaf,
) -> Result<(), RemoteStartError> {
    require_resolve_pin(&dirs.root).await?;
    let mut command = leaf.git(&dirs.root);
    command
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
        .stderr(Stdio::null());
    let ran = run_bounded(command, &dirs.workspace, limits).await;
    leaf.kill_all().await;
    let status = ran?;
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

fn copy_file(
    from: &Path,
    to: &Path,
    budget: &mut u64,
    deadline: std::time::Instant,
    limits: &CheckoutLimits,
) -> Result<(), RemoteStartError> {
    let mut source = std::fs::File::open(from)?;
    let mut target = std::fs::File::create_new(to)?;
    let mut chunk = vec![0u8; COPY_CHUNK];
    loop {
        if std::time::Instant::now() >= deadline {
            return Err(timed_out(limits));
        }
        let read = source.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        let len = u64::try_from(read).map_err(std::io::Error::other)?;
        *budget = budget.checked_sub(len).ok_or_else(|| too_large(limits))?;
        target.write_all(&chunk[..read])?;
    }
    target.set_permissions(source.metadata()?.permissions())?;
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
            copy_file(&entry.path(), &target, budget, deadline, limits)?;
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
