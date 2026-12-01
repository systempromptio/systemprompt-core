//! One platform contract with a Windows, a macOS, a Linux, an Android and an
//! iOS implementation.
//!
//! The contract is every operation of this crate that differs between
//! systems: sealing a secret for the current user, the OS credential store,
//! owner-only files, and the base directories under which the single data
//! root lives. `Native` is the contract's implementation for the target being
//! built, so a target without one does not compile, and no caller branches on
//! the system: this module is the only place in the crate that names one.
//!
//! | Concern | Windows | macOS | Linux | Android | iOS |
//! |---|---|---|---|---|---|
//! | Sealing | DPAPI, current user | AES-256-GCM under a login keychain key | AES-256-GCM under a Secret Service key, else a kernel keyring key, else a key in this process's memory | AES-256-GCM inside the Android Keystore, key non-exportable | AES-256-GCM under an app keychain key |
//! | Credential store | Credential Manager | login keychain | Secret Service, else the kernel keyring | Keystore-sealed files in the container | app keychain |
//! | Owner-only files | protected DACL | `0600`, `O_NOFOLLOW`, owned by the user | the same | the same | the same |
//! | Per-user base | `%LOCALAPPDATA%` | `~/Library/Application Support` | `$XDG_DATA_HOME`, else `~/.local/share` | `Context.getNoBackupFilesDir()` | the container's `Library/Application Support` |
//! | Machine base | `%ProgramData%` | `/Library/Application Support` | `/var/lib` | the same as the per-user base | the same as the per-user base |
//!
//! The Android implementation needs `android::initialise` (Android only) to
//! have run; its portable half (the envelope, the container layout, the
//! sealed-file store) compiles on every target so a host test can drive it.
//!
//! `unsafe` is confined to the Windows FFI modules; the macOS, iOS and Linux
//! modules use safe bindings only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#![deny(unsafe_code)]

pub mod android;
mod contract;
mod dirs;
pub mod instance;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(any(windows, target_os = "linux"))]
mod keyring;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "android")]
pub(crate) use android::Android as Native;
pub(crate) use contract::{CredentialStore, Platform};
pub use dirs::{
    DataRoot, DirsError, Environment, RootName, home_dir, local_data_dir, machine_data_dir,
};
#[cfg(target_os = "ios")]
pub(crate) use ios::Ios as Native;
#[cfg(target_os = "ios")]
pub use ios::KeychainSealer;
#[cfg(target_os = "linux")]
pub use linux::KeyringSealer;
#[cfg(target_os = "linux")]
pub(crate) use linux::Linux as Native;
#[cfg(target_os = "macos")]
pub use macos::KeychainSealer;
#[cfg(target_os = "macos")]
pub(crate) use macos::MacOs as Native;
#[cfg(windows)]
pub use windows::DpapiSealer;
#[cfg(windows)]
pub(crate) use windows::Windows as Native;

// Why: the desktop app is a GUI-subsystem process with no console, so a
// console child started without CREATE_NO_WINDOW opens a window and takes
// the foreground.
#[must_use]
pub(crate) fn windowless_command(program: &str) -> std::process::Command {
    #[cfg_attr(
        not(windows),
        expect(unused_mut, reason = "only Windows sets creation flags")
    )]
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
