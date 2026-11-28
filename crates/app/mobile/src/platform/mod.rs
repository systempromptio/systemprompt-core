//! What differs between the phones: the platform's start-up and the device
//! slice the composition owns.
//!
//! On Android the app's application class calls the JNI initialiser
//! (`android_initialiser!`), which runs the device crate's `initialise`: it
//! installs the cryptography provider, hands the system certificate verifier
//! the JVM and reads the container's directories. [`prepare`] then only
//! checks that this happened. The device slice is the Keystore sealer, the
//! sealed-file credential store, this install's id and the container's
//! directories.
//!
//! On iOS and on a host build (tests, a desktop developer run) there is no
//! JVM. Until the device crate owns an iOS start-up, [`prepare`] installs
//! the process-wide cryptography provider itself, and the device slice is
//! empty: this is the seam an iOS platform module fills.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(target_os = "android")]
pub mod android;
#[cfg(not(target_os = "android"))]
mod other;

#[cfg(target_os = "android")]
pub use android::{DeviceSlice, prepare};
#[cfg(not(target_os = "android"))]
pub use other::{DeviceSlice, prepare};

#[cfg(not(target_os = "ios"))]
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
