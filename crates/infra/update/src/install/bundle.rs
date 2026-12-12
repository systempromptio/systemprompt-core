//! Replacing a macOS app bundle.
//!
//! The artifact is a zipped `.app`, not the `.dmg` humans download: mounting a
//! disk image from a background process is slow and needs cleanup, whereas the
//! zip unpacks straight into a staging directory.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::{probe_writable, running_exe};
use crate::error::UpdateError;

pub(super) fn preflight() -> Result<PathBuf, UpdateError> {
    let bundle = installed_bundle()?;
    probe_writable(&bundle, READ_ONLY_HINT)?;
    Ok(bundle)
}

fn installed_bundle() -> Result<PathBuf, UpdateError> {
    let running = running_bundle()?;
    Ok(match super::translocation::original(&running) {
        Some(original) => {
            tracing::info!(
                running = %running.display(),
                original = %original.display(),
                "update: the app is translocated; updating the bundle it was opened from"
            );
            original
        },
        None => running,
    })
}

// Why: macOS mounts a disk image read-only and an app an administrator
// installed is not writable by a standard user; a translocated app is updated
// where it was opened from, which fails the same way when that is a disk image
// or an administrator's folder, and the fix is the same.
const READ_ONLY_HINT: &str = "quit the app, drag it into /Applications (enter an administrator \
     password if asked) and open it from there; it cannot update itself where it is";

pub(super) fn apply(staged: &Path, bundle: PathBuf) -> Result<PathBuf, UpdateError> {
    let workdir = staged.with_extension("unpack");
    if workdir.exists() {
        crate::fsutil::remove_leftover_dir(&workdir);
    }
    std::fs::create_dir_all(&workdir).map_err(|e| UpdateError::io(&workdir, e))?;

    let result = unpack(staged, &workdir)
        .and_then(|new_bundle| {
            verify_signature(&new_bundle)?;
            Ok(new_bundle)
        })
        .and_then(|new_bundle| swap(&new_bundle, &bundle));

    if let Err(e) = std::fs::remove_dir_all(&workdir) {
        tracing::debug!(error = %e, path = %workdir.display(), "update: unpack cleanup failed");
    }
    result.map(|()| {
        clear_quarantine(&bundle);
        bundle
    })
}

// Why: Gatekeeper translocates a bundle that carries com.apple.quarantine; the
// replacement has passed codesign and spctl, so it must not be translocated on
// its next launch.
fn clear_quarantine(bundle: &Path) {
    let out = crate::platform::command(OsStr::new("/usr/bin/xattr"))
        .arg("-d")
        .arg("-r")
        .arg("com.apple.quarantine")
        .arg(bundle)
        .output();
    if let Err(error) = out {
        tracing::debug!(%error, path = %bundle.display(), "update: quarantine not cleared");
    }
}

fn running_bundle() -> Result<PathBuf, UpdateError> {
    let exe = running_exe()?;
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf)
        .ok_or_else(|| UpdateError::LocateInstall {
            what: "application bundle",
            detail: format!(
                "{} is not inside a .app; a bare binary must be updated with the CLI",
                exe.display()
            ),
        })
}

// Why: ditto preserves bundle symlinks and extended attributes needed for macOS
// signature validation.
fn unpack(archive: &Path, into: &Path) -> Result<PathBuf, UpdateError> {
    let out = crate::platform::command(OsStr::new("/usr/bin/ditto"))
        .arg("-x")
        .arg("-k")
        .arg(archive)
        .arg(into)
        .output()
        .map_err(|source| UpdateError::Tool {
            stage: "unpacking the download",
            tool: "ditto",
            source,
        })?;
    if !out.status.success() {
        return Err(UpdateError::Unpack {
            detail: format!(
                "ditto failed to expand the archive: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        });
    }
    std::fs::read_dir(into)
        .map_err(|e| UpdateError::io(into, e))?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .ok_or_else(|| UpdateError::Unpack {
            detail: "the archive contains no .app bundle".to_owned(),
        })
}

fn verify_signature(bundle: &Path) -> Result<(), UpdateError> {
    let codesign = crate::platform::command(OsStr::new("/usr/bin/codesign"))
        .arg("--verify")
        .arg("--deep")
        .arg("--strict")
        .arg(bundle)
        .output()
        .map_err(|source| UpdateError::Tool {
            stage: "signature verification",
            tool: "codesign",
            source,
        })?;
    if !codesign.status.success() {
        return Err(UpdateError::Signature {
            detail: format!(
                "the downloaded app is not validly signed: {}",
                String::from_utf8_lossy(&codesign.stderr).trim()
            ),
        });
    }

    let spctl = crate::platform::command(OsStr::new("/usr/sbin/spctl"))
        .arg("--assess")
        .arg("--type")
        .arg("execute")
        .arg(bundle)
        .output()
        .map_err(|source| UpdateError::Tool {
            stage: "signature verification",
            tool: "spctl",
            source,
        })?;
    if !spctl.status.success() {
        return Err(UpdateError::Signature {
            detail: format!(
                "the downloaded app was rejected by Gatekeeper: {}",
                String::from_utf8_lossy(&spctl.stderr).trim()
            ),
        });
    }

    tracing::info!(path = %bundle.display(), "update: signature and Gatekeeper assessment passed");
    Ok(())
}

fn swap(new_bundle: &Path, target: &Path) -> Result<(), UpdateError> {
    let backup = crate::fsutil::temp_path_for(target);
    std::fs::rename(target, &backup).map_err(|e| UpdateError::io(target, e))?;

    let out = crate::platform::command(OsStr::new("/usr/bin/ditto"))
        .arg(new_bundle)
        .arg(target)
        .output();

    let copied = match out {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(UpdateError::Unpack {
            detail: format!(
                "ditto failed to install the new bundle: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            ),
        }),
        Err(source) => Err(UpdateError::Tool {
            stage: "installing the new bundle",
            tool: "ditto",
            source,
        }),
    };

    match copied {
        Ok(()) => {
            if let Err(e) = std::fs::remove_dir_all(&backup) {
                tracing::debug!(error = %e, path = %backup.display(), "update: old bundle cleanup failed");
            }
            tracing::info!(path = %target.display(), "update: bundle replaced");
            Ok(())
        },
        Err(e) => {
            match std::fs::remove_dir_all(target) {
                Ok(()) => {},
                Err(cleanup) if cleanup.kind() == std::io::ErrorKind::NotFound => {},
                Err(source) => {
                    return Err(UpdateError::RollbackRemove {
                        failure: Box::new(e),
                        target: target.to_path_buf(),
                        backup,
                        source,
                    });
                },
            }
            if let Err(source) = std::fs::rename(&backup, target) {
                return Err(UpdateError::RollbackRestore {
                    failure: Box::new(e),
                    backup,
                    source,
                });
            }
            Err(e)
        },
    }
}
