//! Running the product's own installer for an update.
//!
//! The harness ships on Windows as a per-user NSIS installer. An update starts
//! the verified setup program silently with the update and relaunch switches;
//! the installer waits for the running process to exit, replaces the files and
//! starts the new build, so the caller quits as soon as the setup has started.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;
use std::process::Command;

use crate::error::UpdateError;

pub const INSTALLER_UPDATE_ARGS: [&str; 3] = ["/S", "/UPDATE=1", "/RELAUNCH=1"];

pub fn installer_command(setup: &Path, args: &[String]) -> Command {
    let mut command = crate::platform::command(setup.as_os_str());
    command.args(args);
    command
}

pub(super) fn launch(setup: &Path, args: &[String]) -> Result<(), UpdateError> {
    let child =
        installer_command(setup, args)
            .spawn()
            .map_err(|source| UpdateError::Installer {
                path: setup.to_path_buf(),
                source,
            })?;
    tracing::info!(
        pid = child.id(),
        path = %setup.display(),
        "update: installer started; the running process must now quit"
    );
    Ok(())
}
