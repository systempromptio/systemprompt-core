//! How the host starts a child: on Windows without a console window, since
//! the engine is linked into a GUI-subsystem binary there and a console child
//! started without the flag opens a window and takes the focus. Conditions on
//! the target system appear here and nowhere else in the host environment.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsStr;

use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(super) fn command(program: &OsStr) -> Command {
    without_console(Command::new(program))
}

#[cfg(windows)]
fn without_console(mut command: Command) -> Command {
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

#[cfg(not(windows))]
const fn without_console(command: Command) -> Command {
    command
}
