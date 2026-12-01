//! Handing a staged update to the platform.
//!
//! Windows runs the NSIS installer silently (`/S`) once the app has exited
//! and starts the app again; the hand-off is a detached `PowerShell` that
//! outlives this process. macOS and Linux have no installer here yet and
//! answer [`UpdateError::Unsupported`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use systemprompt_models::devices::DevicePlatform;

use super::{StagedUpdate, UpdateError};

/// Installs a staged update. The caller exits after a successful
/// [`Installer::install`]; the installer finishes and relaunches the app
/// after it.
pub trait Installer: Send + Sync {
    fn install(&self, staged: &StagedUpdate) -> Result<(), UpdateError>;
}

/// The Windows NSIS installer, run silently, followed by a relaunch of
/// `relaunch`.
#[derive(Debug, Clone)]
pub struct NsisInstaller {
    pub relaunch: PathBuf,
}

impl Installer for NsisInstaller {
    fn install(&self, staged: &StagedUpdate) -> Result<(), UpdateError> {
        if staged.platform != DevicePlatform::Windows {
            return Err(UpdateError::Unsupported {
                platform: staged.platform,
            });
        }
        crate::platform::windowless_command("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &nsis_script(&staged.path, &self.relaunch),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(drop)
            .map_err(|source| UpdateError::io(&staged.path, source))
    }
}

/// The installer of a platform with no update hand-off yet.
#[derive(Debug, Clone, Copy)]
pub struct UnsupportedInstaller {
    pub platform: DevicePlatform,
}

impl Installer for UnsupportedInstaller {
    fn install(&self, _staged: &StagedUpdate) -> Result<(), UpdateError> {
        Err(UpdateError::Unsupported {
            platform: self.platform,
        })
    }
}

#[must_use]
pub fn native_installer(platform: DevicePlatform, relaunch: PathBuf) -> Box<dyn Installer> {
    match platform {
        DevicePlatform::Windows => Box::new(NsisInstaller { relaunch }),
        DevicePlatform::Macos
        | DevicePlatform::Linux
        | DevicePlatform::Ios
        | DevicePlatform::Android
        | DevicePlatform::Unknown => Box::new(UnsupportedInstaller { platform }),
    }
}

// Why: PowerShell single-quoted strings take every character literally
// except the quote itself, which is doubled; the script waits for the
// installer before it starts the app again.
#[must_use]
pub fn nsis_script(installer: &Path, relaunch: &Path) -> String {
    let quote = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "''"));
    format!(
        "Start-Sleep -Seconds 2; Start-Process -Wait -FilePath {} -ArgumentList '/S'; \
         Start-Process -FilePath {}",
        quote(installer),
        quote(relaunch)
    )
}
