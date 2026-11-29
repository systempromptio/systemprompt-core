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
//! starts with no credential and no terminal prompt. The URL carries no
//! user information, and every address its host resolves to must be a public
//! one; the clone is pinned to the address that was checked, follows no
//! redirect, speaks only https, fetches no LFS object, checks no symlink out
//! and runs no hook. The clone's `.git` is then copied to `base`, the
//! instance's own record of what was checked out. An uploaded bundle is
//! refused: this node does not provision one.
//!
//! When the role ends, a checkout's changes are left beside the workspace as
//! `changes.patch`, computed against `base` with the workspace only as the
//! work tree: no configuration, hook, attribute driver or file monitor the
//! role could have written into the workspace's own `.git` is read, and the
//! patch is created anew, never through a link. The data root is removed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use systemprompt_models::net::is_blocked_ip;
use systemprompt_models::sessions::{RepositoryCheckout, WorkspaceSource};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use super::error::RemoteStartError;

const WORKSPACE_DIR: &str = "workspace";
const DATA_DIR: &str = "data";
const BASE_DIR: &str = "base";
const PATCH_FILE: &str = "changes.patch";
const GIT_DIR: &str = ".git";
const GIT: &str = "git";
const HTTPS: &str = "https";
const NO_CONFIG: &str = "/dev/null";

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
}

/// A repository URL that passed every check, with the address it is cloned
/// from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VettedRepository {
    pub url: String,
    pub host: String,
    pub port: u16,
    pub address: IpAddr,
}

impl VettedRepository {
    fn resolve_pin(&self) -> String {
        match self.address {
            IpAddr::V4(v4) => format!("http.curloptResolve={}:{}:{v4}", self.host, self.port),
            IpAddr::V6(v6) => format!("http.curloptResolve={}:{}:[{v6}]", self.host, self.port),
        }
    }
}

fn plain_ref(git_ref: &str) -> bool {
    !git_ref.is_empty()
        && !git_ref.starts_with('-')
        && !git_ref.contains("..")
        && git_ref
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
}

fn refused(repository: &str) -> RemoteStartError {
    RemoteStartError::InvalidCheckout {
        repository: repository.to_owned(),
    }
}

pub async fn vet_repository(repository: &str) -> Result<VettedRepository, RemoteStartError> {
    if repository
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(refused(repository));
    }
    let url = url::Url::parse(repository).map_err(|_unparsed| refused(repository))?;
    let plain = url.scheme() == HTTPS
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    let (Some(host), Some(port)) = (url.host(), url.port_or_known_default()) else {
        return Err(refused(repository));
    };
    if !plain {
        return Err(refused(repository));
    }
    let host_name = match host {
        url::Host::Domain(name) => name.to_owned(),
        url::Host::Ipv4(v4) => v4.to_string(),
        url::Host::Ipv6(v6) => v6.to_string(),
    };
    let addresses: Vec<IpAddr> = tokio::net::lookup_host((host_name.as_str(), port))
        .await
        .map_err(|_unresolved| refused(repository))?
        .map(|addr| addr.ip())
        .collect();
    let Some(address) = addresses.first().copied() else {
        return Err(refused(repository));
    };
    if addresses.iter().any(|ip| is_blocked_ip(*ip)) {
        return Err(refused(repository));
    }
    Ok(VettedRepository {
        url: url.to_string(),
        host: host_name,
        port,
        address,
    })
}

fn git(dir: &Path) -> Command {
    let mut command = Command::new(GIT);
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

pub(crate) async fn provision(
    dirs: &SessionDirs,
    source: &WorkspaceSource,
) -> Result<(), RemoteStartError> {
    let checkout = match source {
        WorkspaceSource::UploadedBundle { .. } => {
            return Err(RemoteStartError::WorkspaceUnsupported);
        },
        WorkspaceSource::RepositoryCheckout(checkout) => Some(checkout),
        WorkspaceSource::None => None,
    };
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
    clone(dirs, checkout, &vetted).await?;
    seal_base(dirs).await?;
    Ok(())
}

async fn clone(
    dirs: &SessionDirs,
    checkout: &RepositoryCheckout,
    vetted: &VettedRepository,
) -> Result<(), RemoteStartError> {
    let output = git(&dirs.root)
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

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &target)?;
        } else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "{} is neither a file nor a directory",
                    entry.path().display()
                ),
            ));
        }
    }
    Ok(())
}

pub async fn seal_base(dirs: &SessionDirs) -> std::io::Result<()> {
    let from = dirs.workspace.join(GIT_DIR);
    let to = dirs.base.clone();
    tokio::task::spawn_blocking(move || copy_tree(&from, &to))
        .await
        .map_err(std::io::Error::other)?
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

#[cfg(unix)]
fn no_follow(options: &mut tokio::fs::OpenOptions) {
    options.custom_flags(nix::libc::O_NOFOLLOW);
}

#[cfg(not(unix))]
const fn no_follow(_options: &mut tokio::fs::OpenOptions) {}

async fn checked(command: &mut Command, step: &str) -> std::io::Result<Vec<u8>> {
    let output = command.output().await?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(std::io::Error::other(format!(
            "git {step} failed with {}",
            output.status
        )))
    }
}

pub async fn write_patch(dirs: &SessionDirs) -> std::io::Result<usize> {
    checked(against_base(dirs).args(["add", "-A", "--", "."]), "add").await?;
    let diff = checked(
        against_base(dirs).args([
            "diff",
            "--cached",
            "--binary",
            "--no-ext-diff",
            "--no-textconv",
        ]),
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
