//! What differs between the phones: the platform's start-up and the device
//! slice the composition owns.
//!
//! It also reads the two inputs the operating system hands the app: a push
//! device token and a scanned pairing code.
//!
//! On Android the app's application class calls the JNI initialiser
//! (`android_initialiser!`), which runs the device crate's `initialise`: it
//! installs the cryptography provider, hands the system certificate verifier
//! the JVM and reads the container's directories. [`prepare`] then only
//! checks that this happened. The device slice is the Keystore sealer, the
//! sealed-file credential store, this install's id and the container's
//! directories.
//!
//! On iOS there is no JVM and no start-up call: [`prepare`] installs the
//! process-wide cryptography provider, and the device slice is the app's
//! Keychain (items readable after the first unlock, on this device only),
//! this install's id and the container's `Library/Application Support`
//! (see `ios`).
//!
//! On a host build (tests, a desktop developer run) [`prepare`] installs the
//! provider and the device slice is empty.
//!
//! [`apns_device_token`] and [`read_pairing_scan`] are exported on every
//! target, so a host test covers what the phones call.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "ios")]
pub mod ios;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod other;
mod pairing;
mod push;
#[cfg(feature = "remote")]
mod remote_store;

#[cfg(target_os = "android")]
pub use android::{DeviceSlice, prepare};
#[cfg(target_os = "ios")]
pub use ios::{DeviceSlice, prepare};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use other::{DeviceSlice, prepare};
pub use pairing::{PairingScan, read_pairing_scan};
pub use push::apns_device_token;
#[cfg(feature = "remote")]
pub(crate) use remote_store::pairing_store;

pub mod target_exports {
    #[cfg(target_os = "ios")]
    pub use super::ios::secure_storage_check;
}

// Why: the HTTP client is built without a cryptography provider, so one must
// be installed before the first client is built or the build panics. Android
// installs it in its JNI start-up.
#[cfg(not(target_os = "android"))]
fn install_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none()
        && rustls::crypto::ring::default_provider()
            .install_default()
            .is_err()
    {
        tracing::debug!("the cryptography provider was installed concurrently");
    }
}

impl From<systemprompt_device::secure::SecureError> for crate::error::MobileError {
    fn from(error: systemprompt_device::secure::SecureError) -> Self {
        use systemprompt_device::secure::SecureError;
        match error {
            SecureError::UserPresenceRequired => Self::UserPresenceRequired,
            SecureError::Rejected { .. } | SecureError::Empty | SecureError::NotUtf8 => {
                Self::CredentialRejected
            },
            SecureError::Unavailable { .. } | SecureError::Unsupported => {
                Self::SecureStorageUnavailable
            },
            other => Self::internal(&other),
        }
    }
}
