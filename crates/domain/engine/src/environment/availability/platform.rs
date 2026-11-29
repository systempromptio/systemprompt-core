//! The operating system this runtime was built for. Conditions on the target
//! system appear here and nowhere else in availability.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::HostPlatform;

pub(super) const fn current() -> HostPlatform {
    if cfg!(target_os = "macos") {
        HostPlatform::MacOs
    } else if cfg!(target_os = "linux") {
        HostPlatform::Linux
    } else if cfg!(windows) {
        HostPlatform::Windows
    } else {
        HostPlatform::Other
    }
}
