//! Unpacking a Linux tarball over the running binary.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::error::UpdateError;

pub(super) fn apply(
    staged: &Path,
    target: PathBuf,
    binary_name: &str,
) -> Result<PathBuf, UpdateError> {
    let workdir = staged.with_extension("unpack");
    if workdir.exists() {
        crate::fsutil::remove_leftover_dir(&workdir);
    }
    std::fs::create_dir_all(&workdir).map_err(|e| UpdateError::io(&workdir, e))?;

    let extracted = unpack(staged, &workdir, binary_name)?;
    let result = swap(&extracted, &target);
    if let Err(e) = std::fs::remove_dir_all(&workdir) {
        tracing::debug!(error = %e, path = %workdir.display(), "update: unpack cleanup failed");
    }
    result.map(|()| target)
}

fn unpack(archive: &Path, into: &Path, binary_name: &str) -> Result<PathBuf, UpdateError> {
    let out = crate::platform::command(OsStr::new("/usr/bin/tar"))
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .output()
        .map_err(|source| UpdateError::Tool {
            stage: "unpacking the download",
            tool: "tar",
            source,
        })?;
    if !out.status.success() {
        return Err(UpdateError::Unpack {
            detail: format!(
            "tar failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        });
    }
    find_binary(into, binary_name).ok_or_else(|| {
        UpdateError::Unpack {
            detail: format!("the archive contains no {binary_name} executable"),
        }
    })
}

fn find_binary(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            subdirs.push(path);
        } else if path.file_name().is_some_and(|n| n == name) {
            return Some(path);
        }
    }
    subdirs.iter().find_map(|d| find_binary(d, name))
}

// Why: overwriting a running executable fails with ETXTBSY; renaming preserves
// its live inode.
fn swap(new_binary: &Path, target: &Path) -> Result<(), UpdateError> {
    let staged_next = crate::fsutil::temp_path_for(target);
    std::fs::copy(new_binary, &staged_next).map_err(|e| UpdateError::io(&staged_next, e))?;

    crate::platform::make_executable(&staged_next).map_err(|e| {
        crate::fsutil::remove_leftover_file(&staged_next);
        UpdateError::io(&staged_next, e)
    })?;

    std::fs::rename(&staged_next, target).map_err(|e| {
        crate::fsutil::remove_leftover_file(&staged_next);
        UpdateError::io(target, e)
    })?;
    tracing::info!(path = %target.display(), "update: binary replaced");
    Ok(())
}
