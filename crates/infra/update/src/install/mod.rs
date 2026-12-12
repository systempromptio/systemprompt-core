//! Installing a verified artifact by the target's strategy.
//!
//! Every strategy is handed a path to bytes whose size and digest have already
//! been checked. A replacing strategy either replaces the install or returns an
//! error having changed nothing; the installer strategy starts the product's
//! own installer and tells the caller to quit so it can replace the files.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod bundle;
mod installer;
mod tarball;
pub mod translocation;

use std::path::{Path, PathBuf};

use crate::error::UpdateError;
use crate::swap;
use crate::target::UpdateTarget;

pub use installer::{INSTALLER_UPDATE_ARGS, installer_command};

/// How a verified download becomes the installed program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallStrategy {
    SwapBinary,
    AppBundle,
    Tarball,
    RunInstaller { args: Vec<String> },
}

impl InstallStrategy {
    #[must_use]
    pub fn native() -> Self {
        match std::env::consts::OS {
            "windows" => Self::SwapBinary,
            "macos" => Self::AppBundle,
            _ => Self::Tarball,
        }
    }

    #[must_use]
    pub fn harness() -> Self {
        if std::env::consts::OS == "windows" {
            Self::installer_update()
        } else {
            Self::native()
        }
    }

    #[must_use]
    pub fn installer_update() -> Self {
        Self::RunInstaller {
            args: INSTALLER_UPDATE_ARGS
                .iter()
                .map(|a| (*a).to_owned())
                .collect(),
        }
    }

    #[must_use]
    pub const fn is_installer(&self) -> bool {
        matches!(self, Self::RunInstaller { .. })
    }
}

/// What the caller does once an install has succeeded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterInstall {
    Relaunch { exe: PathBuf },
    QuitForInstaller { installer: PathBuf },
}

const WINDOWS_HINT: &str = "reinstall to a per-user location, or re-run as Administrator";
const LINUX_HINT: &str = "re-run with sudo, or install to a directory you own such as ~/.local/bin";

pub fn preflight(strategy: &InstallStrategy) -> Result<PathBuf, UpdateError> {
    match strategy {
        InstallStrategy::SwapBinary => probe_running(WINDOWS_HINT),
        InstallStrategy::Tarball => probe_running(LINUX_HINT),
        InstallStrategy::AppBundle => bundle::preflight(),
        InstallStrategy::RunInstaller { .. } => running_exe(),
    }
}

pub fn replace(
    target: &UpdateTarget,
    artifact: &Path,
    dest: PathBuf,
) -> Result<PathBuf, UpdateError> {
    match &target.install {
        InstallStrategy::SwapBinary => {
            swap::swap(artifact, &dest, &swap::SwapNonce::generate())?;
            Ok(dest)
        },
        InstallStrategy::Tarball => tarball::apply(artifact, dest, &target.binary_name),
        InstallStrategy::AppBundle => bundle::apply(artifact, dest),
        InstallStrategy::RunInstaller { .. } => Err(UpdateError::InstallerOnly),
    }
}

pub fn install(target: &UpdateTarget, artifact: &Path) -> Result<AfterInstall, UpdateError> {
    if let InstallStrategy::RunInstaller { args } = &target.install {
        installer::launch(artifact, args)?;
        return Ok(AfterInstall::QuitForInstaller {
            installer: artifact.to_path_buf(),
        });
    }
    let dest = preflight(&target.install)?;
    let exe = replace(target, artifact, dest)?;
    Ok(AfterInstall::Relaunch { exe })
}

pub fn relaunch(installed: &Path) -> Result<(), UpdateError> {
    crate::platform::relaunch_command(installed)
        .spawn()
        .map(|child| {
            tracing::info!(pid = child.id(), path = %installed.display(), "update: relaunched");
        })
        .map_err(UpdateError::Relaunch)
}

pub fn sweep_leftovers(strategy: &InstallStrategy) {
    if !matches!(strategy, InstallStrategy::SwapBinary) {
        return;
    }
    if let Ok(exe) = running_exe() {
        swap::sweep(&exe);
    }
}

fn probe_running(hint: &str) -> Result<PathBuf, UpdateError> {
    let target = running_exe()?;
    probe_writable(&target, hint)?;
    Ok(target)
}

// Why: permission bits do not account for macOS SIP or read-only mounts.
pub(crate) fn probe_writable(path: &Path, hint: &str) -> Result<(), UpdateError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let probe = crate::fsutil::temp_path_for(&parent.join(".update-probe"));
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            if let Err(e) = std::fs::remove_file(&probe) {
                tracing::debug!(error = %e, path = %probe.display(), "update: probe cleanup failed");
            }
            Ok(())
        },
        Err(_) => Err(UpdateError::NotWritable {
            path: path.to_path_buf(),
            hint: hint.to_owned(),
        }),
    }
}

pub fn installed_path() -> Result<PathBuf, UpdateError> {
    let exe = running_exe()?;
    if std::env::consts::OS != "macos" {
        return Ok(exe);
    }
    Ok(exe
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map_or_else(|| exe.clone(), Path::to_path_buf))
}

// Why: a macOS bundle runs `Contents/MacOS/<CFBundleExecutable>`, and the
// name differs per brand; the running image is the one place it is known.
pub fn program_file(installed: &Path) -> Result<PathBuf, UpdateError> {
    if installed.extension().is_none_or(|e| e != "app") {
        return Ok(installed.to_path_buf());
    }
    let exe = running_exe()?;
    let name = exe.file_name().ok_or_else(|| UpdateError::LocateInstall {
        what: "bundle executable",
        detail: format!("{} has no file name", exe.display()),
    })?;
    Ok(installed.join("Contents").join("MacOS").join(name))
}

pub fn running_exe() -> Result<PathBuf, UpdateError> {
    let exe = std::env::current_exe().map_err(UpdateError::LocateExe)?;
    Ok(std::fs::canonicalize(&exe).unwrap_or(exe))
}
