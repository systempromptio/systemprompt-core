//! The directories of one `Remote` session and the workspace provisioned in
//! them.
//!
//! A session owns `<sessions root>/<context id>`: `workspace` is what the
//! role works on and `data` is the role's own data root (its sign-in and
//! session store). Nothing outside the session's own root is writable to its
//! role, so one session cannot reach another's workspace or credentials.
//!
//! `None` provisions an empty scratch workspace. A repository checkout is a
//! shallow clone of an https repository at a plain ref, made before the role
//! starts with no credential and no terminal prompt. An uploaded bundle is
//! refused: this node does not provision one. When the role ends, a
//! checkout's changes are left beside the workspace as `changes.patch`, and
//! the data root is removed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use systemprompt_models::sessions::{RepositoryCheckout, WorkspaceSource};
use tokio::process::Command;

use super::error::RemoteStartError;

const WORKSPACE_DIR: &str = "workspace";
const DATA_DIR: &str = "data";
const PATCH_FILE: &str = "changes.patch";
const GIT: &str = "git";

/// One session's directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionDirs {
    pub root: PathBuf,
    pub workspace: PathBuf,
    pub data: PathBuf,
}

impl SessionDirs {
    #[must_use]
    pub fn under(root: PathBuf) -> Self {
        Self {
            workspace: root.join(WORKSPACE_DIR),
            data: root.join(DATA_DIR),
            root,
        }
    }

    #[must_use]
    pub fn patch(&self) -> PathBuf {
        self.root.join(PATCH_FILE)
    }
}

fn plain_ref(git_ref: &str) -> bool {
    !git_ref.is_empty()
        && !git_ref.starts_with('-')
        && git_ref
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
}

fn checkable(checkout: &RepositoryCheckout) -> bool {
    checkout.repository.starts_with("https://")
        && !checkout.repository.chars().any(char::is_whitespace)
        && plain_ref(&checkout.git_ref)
}

fn git(dir: &Path) -> Command {
    let mut command = Command::new(GIT);
    command
        .current_dir(dir)
        .env_clear()
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    if let Some(path) = std::env::var_os("PATH") {
        command.env("PATH", path);
    }
    command
}

pub(crate) async fn provision(
    dirs: &SessionDirs,
    source: &WorkspaceSource,
) -> Result<(), RemoteStartError> {
    if let WorkspaceSource::UploadedBundle { .. } = source {
        return Err(RemoteStartError::WorkspaceUnsupported);
    }
    if let WorkspaceSource::RepositoryCheckout(checkout) = source
        && !checkable(checkout)
    {
        return Err(RemoteStartError::InvalidCheckout {
            repository: checkout.repository.clone(),
        });
    }
    tokio::fs::create_dir_all(&dirs.data).await?;
    let WorkspaceSource::RepositoryCheckout(checkout) = source else {
        tokio::fs::create_dir_all(&dirs.workspace).await?;
        return Ok(());
    };
    let output = git(&dirs.root)
        .args(["clone", "--depth", "1", "--branch", &checkout.git_ref, "--"])
        .arg(&checkout.repository)
        .arg(&dirs.workspace)
        .output()
        .await?;
    if output.status.success() {
        Ok(())
    } else {
        Err(RemoteStartError::CheckoutFailed {
            status: output.status.to_string(),
        })
    }
}

pub(crate) async fn leave_changes(dirs: &SessionDirs, source: &WorkspaceSource) {
    if let WorkspaceSource::RepositoryCheckout(_) = source {
        match write_patch(dirs).await {
            Ok(bytes) => {
                tracing::info!(root = %dirs.root.display(), bytes, "remote checkout changes left as a patch");
            },
            Err(error) => {
                tracing::warn!(root = %dirs.root.display(), %error, "remote checkout changes not left");
            },
        }
    }
    if let Err(error) = tokio::fs::remove_dir_all(&dirs.data).await {
        tracing::warn!(root = %dirs.root.display(), %error, "remote role data root not removed");
    }
}

async fn write_patch(dirs: &SessionDirs) -> std::io::Result<usize> {
    git(&dirs.workspace).args(["add", "-A"]).output().await?;
    let diff = git(&dirs.workspace)
        .args(["diff", "--cached", "--binary"])
        .output()
        .await?;
    tokio::fs::write(dirs.patch(), &diff.stdout).await?;
    Ok(diff.stdout.len())
}

pub(crate) async fn discard(dirs: &SessionDirs) {
    if let Err(error) = tokio::fs::remove_dir_all(&dirs.root).await {
        tracing::debug!(root = %dirs.root.display(), %error, "refused remote session directory not removed");
    }
}
