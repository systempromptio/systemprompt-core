//! Where the update steps meet the operating system: starting a child process
//! and marking a file executable. Conditions on the target system appear here
//! and nowhere else in the crate.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsStr;
#[cfg(windows)]
use std::os::windows::process::CommandExt as _;
use std::path::Path;
use std::process::{Command, Stdio};

// Why: the desktop products are Windows GUI-subsystem binaries with no
// console, so a console child started without CREATE_NO_WINDOW opens a window
// and takes the foreground; a child in its own process group outlives the
// parent's console control events.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

pub(crate) fn command(program: &OsStr) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    command
}

#[cfg(unix)]
pub(crate) fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
pub(crate) const fn make_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

pub(crate) fn relaunch_command(installed: &Path) -> Command {
    if cfg!(target_os = "macos") && installed.extension().is_some_and(|e| e == "app") {
        let mut open = command(OsStr::new("/usr/bin/open"));
        open.arg("-n").arg(installed);
        return open;
    }
    command(installed.as_os_str())
}
