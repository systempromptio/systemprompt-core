//! How a `Remote` session's directory is left once its role has ended: a
//! checkout's changes written as `changes.patch`, the workspace and the
//! private `base` removed once those changes are left, the data root removed
//! once the role's credentials are revoked (or kept, with an `ended` marker,
//! for the start-up sweep), and what a stopped server left behind cleared by
//! that sweep. A session that will not be re-launched has its `released`
//! marker and its recorded engine session removed (`forget_markers`).
//!
//! A workspace whose changes could not be written is kept, so its changes are
//! recoverable until the next start-up sweep, which tries the patch once more
//! and then removes the workspace and `base` whatever the outcome: a node's
//! disk never keeps a finished session's workspace past one restart. What is
//! left of a finished session is its `owner.lock` and its patch.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;
use std::time::Duration;

use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::WorkspaceSource;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use super::super::error::RoleNotRevoked;
use super::{SessionDirs, git, run_captured};

const MAX_PATCH_BYTES: u64 = 64 * 1024 * 1024;
const PATCH_STEP_TIMEOUT: Duration = Duration::from_mins(5);

fn against_base(dirs: &SessionDirs) -> Command {
    let mut command = git(&dirs.workspace);
    command
        .env("GIT_DIR", &dirs.base)
        .env("GIT_WORK_TREE", &dirs.workspace);
    command
}

async fn remove_tree(dirs: &SessionDirs, tree: &Path) -> bool {
    match tokio::fs::remove_dir_all(tree).await {
        Ok(()) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(error) => {
            tracing::warn!(root = %dirs.root.display(), tree = %tree.display(), %error, "a finished remote session's directory was not removed");
            false
        },
    }
}

async fn clear_workspace(dirs: &SessionDirs) -> bool {
    let workspace = remove_tree(dirs, &dirs.workspace).await;
    let base = remove_tree(dirs, &dirs.base).await;
    workspace && base
}

async fn left_as_patch(dirs: &SessionDirs) -> bool {
    match write_patch(dirs).await {
        Ok(bytes) => {
            tracing::info!(root = %dirs.root.display(), bytes, "remote checkout changes left as a patch");
            true
        },
        Err(error) => {
            tracing::warn!(root = %dirs.root.display(), %error, "remote checkout changes not left; the workspace is kept until the start-up sweep");
            false
        },
    }
}

pub async fn leave_changes(dirs: &SessionDirs, source: &WorkspaceSource, revoked: bool) {
    let left = match source {
        WorkspaceSource::RepositoryCheckout(_) => left_as_patch(dirs).await,
        WorkspaceSource::None | WorkspaceSource::UploadedBundle { .. } => true,
    };
    if left {
        clear_workspace(dirs).await;
    }
    if !revoked {
        return;
    }
    if let Err(error) = tokio::fs::remove_dir_all(&dirs.data).await {
        tracing::warn!(root = %dirs.root.display(), %error, "remote role data root not removed");
    }
}

pub(crate) async fn retain_for_sweep(
    dirs: &SessionDirs,
    revoked: Result<(), RoleNotRevoked>,
    recorded: bool,
) {
    let Err(error) = revoked else {
        return;
    };
    tracing::warn!(root = %dirs.root.display(), %error, "remote role credentials not revoked; the data root is kept for the start-up sweep");
    if !recorded {
        return;
    }
    if let Err(error) = tokio::fs::write(dirs.ended_marker(), b"").await {
        tracing::warn!(root = %dirs.root.display(), %error, "the recorded end of a remote session was not marked");
    }
}

pub(crate) async fn clear_leftovers(dirs: &SessionDirs) -> std::io::Result<bool> {
    let workspace = tokio::fs::try_exists(&dirs.workspace).await?;
    let base = tokio::fs::try_exists(&dirs.base).await?;
    if !workspace && !base {
        return Ok(false);
    }
    if workspace && base && !tokio::fs::try_exists(dirs.patch()).await? {
        left_as_patch(dirs).await;
    }
    Ok(clear_workspace(dirs).await)
}

#[cfg(unix)]
fn no_follow(options: &mut tokio::fs::OpenOptions) {
    options.custom_flags(nix::libc::O_NOFOLLOW);
}

#[cfg(not(unix))]
const fn no_follow(_options: &mut tokio::fs::OpenOptions) {}

async fn checked(command: Command, step: &str) -> std::io::Result<Vec<u8>> {
    let (stdout, status) = run_captured(command, MAX_PATCH_BYTES, PATCH_STEP_TIMEOUT).await?;
    if status.success() {
        Ok(stdout)
    } else {
        Err(std::io::Error::other(format!(
            "git {step} failed with {status}"
        )))
    }
}

fn step(dirs: &SessionDirs, args: &[&str]) -> Command {
    let mut command = against_base(dirs);
    command.args(args);
    command
}

pub async fn write_patch(dirs: &SessionDirs) -> std::io::Result<usize> {
    checked(step(dirs, &["add", "-A", "--", "."]), "add").await?;
    let diff = checked(
        step(
            dirs,
            &[
                "diff",
                "--cached",
                "--binary",
                "--no-ext-diff",
                "--no-textconv",
            ],
        ),
        "diff",
    )
    .await?;
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create_new(true);
    no_follow(&mut options);
    let mut patch = options.open(dirs.patch()).await?;
    patch.write_all(&diff).await?;
    patch.flush().await?;
    Ok(diff.len())
}

pub(crate) async fn discard(dirs: &SessionDirs) {
    if let Err(error) = tokio::fs::remove_dir_all(&dirs.root).await {
        tracing::debug!(root = %dirs.root.display(), %error, "refused remote session directory not removed");
    }
}

pub(crate) async fn forget_markers(dirs: &SessionDirs, context_id: &ContextId) {
    for marker in [dirs.released_marker(), dirs.engine_session()] {
        if let Err(error) = tokio::fs::remove_file(&marker).await
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%context_id, %error, "an ended session's marker was not removed");
        }
    }
}
