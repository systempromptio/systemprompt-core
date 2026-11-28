//! The seam between the Android sealer and the Keystore: what the sealer asks
//! of a non-exportable AES-256-GCM key, and the typed ways that can fail.
//!
//! The key never leaves the Keystore, so the sealer hands plaintext in and
//! takes ciphertext and the nonce the Keystore chose back out. On Android the
//! cipher is the JNI one; a host test supplies its own behind the same trait.
//! A Java exception is mapped by its class name, dotted as `Class.getName`
//! gives it or slashed as a JNI descriptor writes it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::num::NonZeroU32;

use zeroize::Zeroizing;

pub const IV_LEN: usize = 12;
pub const TAG_LEN: usize = 16;

/// How a Keystore key is guarded beyond belonging to this app.
///
/// `Device` keys open whenever the app runs. A `UserPresence` key opens
/// only within `validity` seconds of the user proving presence (a strong
/// biometric or the device credential); outside that window the Keystore
/// refuses and the sealer answers
/// [`crate::secure::SecureError::UserPresenceRequired`], which the app meets by
/// showing the system prompt and retrying.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyProtection {
    Device,
    UserPresence { validity: NonZeroU32 },
}

impl KeyProtection {
    const fn magic(self) -> &'static [u8; MAGIC_LEN] {
        match self {
            Self::Device => b"spak1\0",
            Self::UserPresence { .. } => b"spau1\0",
        }
    }

    const fn alias_suffix(self) -> &'static str {
        match self {
            Self::Device => "sealing key",
            Self::UserPresence { .. } => "user-presence sealing key",
        }
    }
}

pub(super) const MAGIC_LEN: usize = 6;

/// One Keystore key: the alias it is stored under and how it is guarded.
///
/// The alias is derived from the app id, so each brand and channel has its
/// own key, and from the protection, so a gated and an ungated key never
/// share an alias. The alias is also the authenticated data of every seal.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeySpec {
    alias: String,
    protection: KeyProtection,
}

impl KeySpec {
    #[must_use]
    pub fn new(app_id: &str, protection: KeyProtection) -> Self {
        Self {
            alias: format!("{app_id} {}", protection.alias_suffix()),
            protection,
        }
    }

    #[must_use]
    pub fn alias(&self) -> &str {
        &self.alias
    }

    #[must_use]
    pub const fn protection(&self) -> KeyProtection {
        self.protection
    }

    pub(super) const fn magic(&self) -> &'static [u8; MAGIC_LEN] {
        self.protection.magic()
    }
}

/// What the Keystore returned for one encryption: the nonce it chose and the
/// ciphertext with its tag appended.
#[derive(Clone, PartialEq, Eq)]
pub struct Encrypted {
    pub iv: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

impl fmt::Debug for Encrypted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Encrypted")
            .field("iv_len", &self.iv.len())
            .field("ciphertext_len", &self.ciphertext.len())
            .finish()
    }
}

/// Why the Keystore refused an operation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CipherError {
    #[error("the Keystore holds no key under this alias")]
    KeyAbsent,
    #[error("the Keystore key was permanently invalidated")]
    KeyInvalidated,
    #[error("the key opens only after the user proves presence")]
    UserPresenceRequired,
    #[error("the ciphertext does not authenticate under this key")]
    Tampered,
    #[error("the Keystore cannot be used right now: {reason}")]
    Unavailable { reason: String },
}

impl CipherError {
    #[must_use]
    pub fn from_exception_class(class_name: &str) -> Self {
        let dotted = class_name.replace('/', ".");
        match dotted.as_str() {
            "android.security.keystore.UserNotAuthenticatedException" => Self::UserPresenceRequired,
            "android.security.keystore.KeyPermanentlyInvalidatedException" => Self::KeyInvalidated,
            "javax.crypto.AEADBadTagException" => Self::Tampered,
            _ => Self::Unavailable {
                reason: format!("the Keystore threw {dotted}"),
            },
        }
    }
}

/// A Keystore that holds non-exportable AES-256-GCM keys and runs the cipher
/// inside itself.
///
/// `encrypt` creates the key on first use with the spec's protection and
/// returns the nonce it generated; `decrypt` never creates a key.
pub trait KeystoreCipher: Send + Sync + fmt::Debug {
    fn encrypt(
        &self,
        key: &KeySpec,
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<Encrypted, CipherError>;

    fn decrypt(
        &self,
        key: &KeySpec,
        iv: &[u8; IV_LEN],
        aad: &[u8],
        ciphertext: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, CipherError>;

    fn delete_key(&self, key: &KeySpec) -> Result<(), CipherError>;
}
