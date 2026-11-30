//! Host builds (tests, a desktop developer run): no phone platform, and no
//! device slice.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::error::MobileError;

/// The device slice of a build with no phone platform module: empty.
#[derive(Debug, Clone, Copy, Default)]
pub struct DeviceSlice;

impl DeviceSlice {
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the signature is the platform contract; the phone slices can fail to open"
    )]
    pub const fn open(_app_id: &str) -> Result<Self, MobileError> {
        Ok(Self)
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature is the platform contract; the Android start-up check can fail"
)]
pub fn prepare() -> Result<(), MobileError> {
    crate::platform::install_provider();
    Ok(())
}
