//! Unpacking a Linux tarball over the running binary.
//!
//! Shared libraries packed beside the executable are installed beside it
//! first, so a program that loads one finds the version it was released with.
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
    let result = libraries(&extracted)
        .iter()
        .try_for_each(|library| install_beside(library, &target))
        .and_then(|()| swap(&extracted, &target));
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
    find_binary(into, binary_name).ok_or_else(|| UpdateError::Unpack {
        detail: format!("the archive contains no {binary_name} executable"),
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

fn is_library(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("so"))
                || name.contains(".so.")
        })
}

fn libraries(extracted: &Path) -> Vec<PathBuf> {
    let Some(entries) = extracted
        .parent()
        .and_then(|dir| std::fs::read_dir(dir).ok())
    else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| is_library(path))
        .collect()
}

fn install_beside(library: &Path, target: &Path) -> Result<(), UpdateError> {
    library
        .file_name()
        .map_or(Ok(()), |name| swap(library, &target.with_file_name(name)))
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
    tracing::info!(path = %target.display(), "update: file replaced");
    Ok(())
}
