//! Android: Keystore sealing over the app container.
//!
//! A Keystore key seals, its ciphertext lives in the app container, files are
//! the Unix owner-only files, and the base directories are the container's,
//! read from the application `Context` at start-up.
//!
//! The JVM is reached only through `initialise` (built for Android only), which
//! the binding library's JNI entry point calls once before anything else, and
//! through the Keystore calls after it. Until it has run the sealer and the
//! credential store report themselves unavailable and no base directory is
//! known. No secret crosses to Kotlin: the app hands its `Context` in and
//! answers a [`crate::secure::SecureError::UserPresenceRequired`] by showing
//! the system prompt and retrying.
//!
//! The envelope, the key specification, the error mapping, the container
//! layout, the sealed-file credential store and the install id are the same
//! code on every target, so a host test drives them with its own
//! [`KeystoreCipher`]; the JNI half compiles for Android alone.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod app_dirs;
mod cipher;
mod credentials;
#[cfg(target_os = "android")]
mod keystore;
#[cfg(target_os = "android")]
mod platform;
#[cfg(target_os = "android")]
mod runtime;
mod sealer;

pub use app_dirs::AppDirs;
pub use cipher::{CipherError, Encrypted, IV_LEN, KeyProtection, KeySpec, KeystoreCipher, TAG_LEN};
pub use credentials::{SealedFileStore, install_id};
#[cfg(target_os = "android")]
pub(crate) use platform::Android;
#[cfg(target_os = "android")]
pub use platform::{app_dirs, platform_install_id};
#[cfg(target_os = "android")]
pub use runtime::{InitialiseError, initialise};
pub use sealer::KeystoreSealer;
