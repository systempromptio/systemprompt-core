//! The directories of one `Remote` session and the workspace provisioned in
//! them.
//!
//! A session owns `<sessions root>/<context id>`: `workspace` is what the
//! role works on and `data` is the role's own data root (its sign-in and
//! session store). Those two are the only directories the role can write;
//! the session root itself, the private repository record `base` and the
//! patch are the instance's alone, so one session cannot reach another's
//! workspace or credentials and no role can plant what the instance reads.
//!
//! `None` provisions an empty scratch workspace. A repository checkout is a
//! shallow clone of an https repository at a plain ref, made before the role
//! starts with no credential and no terminal prompt, inside a cgroup leaf of
//! its own under the node's delegated parent (a node with none refuses a
//! checkout `IsolationUnavailable` before anything is fetched). The URL carries
//! no user information, and every address its host resolves to must be a public
//! one; the clone is pinned to the address that was checked, follows no
//! redirect, speaks only https, fetches no LFS object, checks no symlink out
//! and runs no hook. The clone's `.git` is then copied to `base`, the
//! instance's own record of what was checked out. An uploaded bundle is
//! refused: this node does not provision one. The session root also holds
//! `owner.lock`, the lock the instance holds while it runs the session
//! (`SessionOwner`).
//!
//! When the role ends, a checkout's changes are left beside the workspace as
//! `changes.patch`, computed against `base` with the workspace only as the
//! work tree: no configuration, hook, attribute driver or file monitor the
//! role could have written into the workspace's own `.git` is read, and the
//! patch is created anew, never through a link, and is left only when it is
//! at most `MAX_PATCH_BYTES`. Each git step of the patch leads a process group
//! of its own and has `PATCH_STEP_TIMEOUT`; past either bound the group is
//! killed and waited for before the step fails ([`run_captured`]). The data
//! root is removed once the role's
//! credentials are revoked; when they are not, it is kept so the start-up
//! sweep finds the session and revokes them, beside an `ended` marker when
//! the session's outcome was already recorded, which the sweep keeps.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::{ModeUnavailable, WorkspaceSource};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use super::config::RemoteRuntimeConfig;
use super::error::{RemoteStartError, RoleNotRevoked};
use super::sweep::checkout_cgroup_leaf;

mod captured;
mod checkout;
mod leaf;
mod vet;
pub use captured::run_captured;
pub(crate) use captured::written_bytes;
use checkout::clone;
pub use checkout::{resolve_pin_supported, run_bounded, seal_base};
pub use leaf::CheckoutLeaf;
pub use vet::{VettedRepository, vet_repository};
use vet::{plain_ref, refused};

const WORKSPACE_DIR: &str = "workspace";
const DATA_DIR: &str = "data";
const BASE_DIR: &str = "base";
const PATCH_FILE: &str = "changes.patch";
const OWNER_LOCK: &str = "owner.lock";
const ENDED_MARKER: &str = "ended";
pub(super) const GIT_DIR: &str = ".git";
const GIT: &str = "git";
const HTTPS: &str = "https";
const NO_CONFIG: &str = "/dev/null";
const MAX_PATCH_BYTES: u64 = 64 * 1024 * 1024;
const PATCH_STEP_TIMEOUT: Duration = Duration::from_mins(5);

const HARDENED: [&str; 14] = [
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.attributesFile=/dev/null",
    "-c",
    "core.symlinks=false",
    "-c",
    "protocol.allow=never",
    "-c",
    "protocol.https.allow=always",
    "-c",
    "http.followRedirects=false",
];

/// One session's directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionDirs {
    pub root: PathBuf,
    pub workspace: PathBuf,
    pub data: PathBuf,
    pub base: PathBuf,
}

impl SessionDirs {
    #[must_use]
    pub fn under(root: PathBuf) -> Self {
        Self {
            workspace: root.join(WORKSPACE_DIR),
            data: root.join(DATA_DIR),
            base: root.join(BASE_DIR),
            root,
        }
    }

    #[must_use]
    pub fn patch(&self) -> PathBuf {
        self.root.join(PATCH_FILE)
    }

    #[must_use]
    pub fn owner_lock(&self) -> PathBuf {
        self.root.join(OWNER_LOCK)
    }

    #[must_use]
    pub fn ended_marker(&self) -> PathBuf {
        self.root.join(ENDED_MARKER)
    }
}

pub(super) fn git(dir: &Path) -> Command {
    hardened(Command::new(GIT), dir)
}

fn hardened(mut command: Command, dir: &Path) -> Command {
    command
        .current_dir(dir)
        .env_clear()
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", NO_CONFIG)
        .env("GIT_ALLOW_PROTOCOL", HTTPS)
        .env("GIT_LFS_SKIP_SMUDGE", "1")
        .args(HARDENED)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    if let Some(path) = std::env::var_os("PATH") {
        command.env("PATH", path);
    }
    command
}

fn against_base(dirs: &SessionDirs) -> Command {
    let mut command = git(&dirs.workspace);
    command
        .env("GIT_DIR", &dirs.base)
        .env("GIT_WORK_TREE", &dirs.workspace);
    command
}

// Why: a checkout runs on the host, outside the role's sandbox; without a
// cgroup leaf a helper that leaves its process group outlives every kill.
const fn unconfined(config: &RemoteRuntimeConfig) -> RemoteStartError {
    RemoteStartError::IsolationUnavailable {
        isolation: config.isolation,
        reason: ModeUnavailable::NoSandboxBackend,
    }
}

pub(crate) async fn provision(
    dirs: &SessionDirs,
    source: &WorkspaceSource,
    config: &RemoteRuntimeConfig,
    context_id: &ContextId,
) -> Result<(), RemoteStartError> {
    let checkout = match source {
        WorkspaceSource::UploadedBundle { .. } => {
            return Err(RemoteStartError::WorkspaceUnsupported);
        },
        WorkspaceSource::RepositoryCheckout(checkout) => Some(checkout),
        WorkspaceSource::None => None,
    };
    if checkout.is_some() && config.cgroup_parent.is_none() {
        return Err(unconfined(config));
    }
    let vetted = match checkout {
        Some(checkout) if plain_ref(&checkout.git_ref) => {
            Some(vet_repository(&checkout.repository).await?)
        },
        Some(checkout) => return Err(refused(&checkout.repository)),
        None => None,
    };
    tokio::fs::create_dir_all(&dirs.data).await?;
    let (Some(checkout), Some(vetted)) = (checkout, vetted) else {
        tokio::fs::create_dir_all(&dirs.workspace).await?;
        return Ok(());
    };
    let Some(parent) = config.cgroup_parent.as_deref() else {
        return Err(unconfined(config));
    };
    let leaf = CheckoutLeaf::create(parent, &checkout_cgroup_leaf(context_id))?;
    clone(dirs, checkout, &vetted, &config.checkout, &leaf).await?;
    drop(leaf);
    seal_base(dirs, &config.checkout).await?;
    Ok(())
}

pub(crate) async fn leave_changes(dirs: &SessionDirs, source: &WorkspaceSource, revoked: bool) {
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
