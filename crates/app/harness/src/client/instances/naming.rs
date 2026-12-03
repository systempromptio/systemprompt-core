//! How this computer is named: to the instance (the device name a sign-in
//! registers) and in the views (`This Mac`, `This PC`, `This computer`).
//!
//! The device name is the product and the computer's name, as `DynWork` names
//! it (`Dynwork on studio`); the computer's name drops the `.local` a Mac's
//! Bonjour name carries.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::devices::DevicePlatform;

const BONJOUR_SUFFIX: &str = ".local";

/// This computer as the views name it; the words come from the locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThisDevice {
    Mac,
    Pc,
    Computer,
}

impl ThisDevice {
    #[must_use]
    pub const fn of(platform: DevicePlatform) -> Self {
        match platform {
            DevicePlatform::Macos => Self::Mac,
            DevicePlatform::Windows => Self::Pc,
            DevicePlatform::Linux
            | DevicePlatform::Android
            | DevicePlatform::Ios
            | DevicePlatform::Unknown => Self::Computer,
        }
    }
}

#[must_use]
pub fn computer_label(hostname: &str) -> String {
    let name = hostname.trim();
    name.strip_suffix(BONJOUR_SUFFIX)
        .filter(|stripped| !stripped.is_empty())
        .unwrap_or(name)
        .to_owned()
}

#[must_use]
pub fn device_name(product: &str, hostname: &str) -> String {
    let computer = computer_label(hostname);
    let product = product.trim();
    match (product.is_empty(), computer.is_empty()) {
        (false, false) => format!("{product} on {computer}"),
        (false, true) => product.to_owned(),
        (true, _) => computer,
    }
}
