//! A repository checkout: the shallow clone into the workspace and the copy
//! of its `.git` the instance keeps as `base`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use systemprompt_models::sessions::RepositoryCheckout;

use super::super::error::RemoteStartError;
use super::{GIT_DIR, SessionDirs, VettedRepository, git};

pub(super) async fn clone(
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
