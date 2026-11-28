//! iOS and host builds: no JVM, and no device slice yet.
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
        reason = "the signature is the platform contract; the Android slice can fail to open"
    )]
    pub const fn open(_app_id: &str) -> Result<Self, MobileError> {
        Ok(Self)
    }
}

// Why: the HTTP client is built without a cryptography provider, so one must
// be installed before the first client is built or the build panics.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature is the platform contract; the Android start-up check can fail"
)]
pub fn prepare() -> Result<(), MobileError> {
    if rustls::crypto::CryptoProvider::get_default().is_none()
        && rustls::crypto::ring::default_provider()
            .install_default()
            .is_err()
    {
        tracing::debug!("the cryptography provider was installed concurrently");
    }
    Ok(())
}
