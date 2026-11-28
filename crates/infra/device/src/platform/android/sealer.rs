//! Sealing for the app on Android: AES-256-GCM under a non-exportable key the
//! Android Keystore holds for this app. Rust keeps only the envelope.
//!
//! An envelope is the protection's six-byte magic, the twelve-byte nonce the
//! Keystore chose, then the ciphertext and its sixteen-byte tag. A ciphertext
//! is opened only by a sealer of the protection that sealed it.
//!
//! A failed seal never rejects anything, since a seal can be retried; a failed
//! open rejects the ciphertext when the key is gone or dead or the ciphertext
//! does not authenticate, and asks for the user when the key is gated.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::{fmt, io};

use zeroize::Zeroizing;

use super::cipher::{CipherError, IV_LEN, KeySpec, KeystoreCipher, MAGIC_LEN, TAG_LEN};
use crate::secure::{Sealer, SecureError};

const HEADER_LEN: usize = MAGIC_LEN + IV_LEN;
const PROBE: &[u8] = b"sp-secure availability probe";

/// Seals with an AES-256-GCM key the Keystore holds under the spec's alias.
///
/// The alias is the authenticated data, so a ciphertext of one brand or
/// channel never opens under another's key. A key the Keystore reports
/// permanently invalidated (the user removed the screen lock, or changed
/// their biometrics for a gated key) is deleted and created afresh on the
/// next seal; what it sealed is rejected and the user signs in again.
pub struct KeystoreSealer<C> {
    key: KeySpec,
    cipher: C,
}

impl<C: KeystoreCipher> fmt::Debug for KeystoreSealer<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeystoreSealer")
            .field("key", &self.key)
            .field("cipher", &self.cipher)
            .finish()
    }
}

impl<C: KeystoreCipher> KeystoreSealer<C> {
    #[must_use]
    pub const fn new(key: KeySpec, cipher: C) -> Self {
        Self { key, cipher }
    }

    #[must_use]
    pub const fn key(&self) -> &KeySpec {
        &self.key
    }

    pub fn delete_key(&self) -> Result<(), SecureError> {
        self.cipher.delete_key(&self.key).map_err(sealing)
    }

    fn aad(&self) -> &[u8] {
        self.key.alias().as_bytes()
    }

    fn encrypt(&self, plaintext: &[u8]) -> Result<super::cipher::Encrypted, CipherError> {
        match self.cipher.encrypt(&self.key, self.aad(), plaintext) {
            Err(CipherError::KeyInvalidated) => {
                tracing::warn!(
                    alias = self.key.alias(),
                    "the Keystore key was invalidated; creating a new one"
                );
                self.cipher.delete_key(&self.key)?;
                self.cipher.encrypt(&self.key, self.aad(), plaintext)
            },
            other => other,
        }
    }
}

#[must_use]
fn sealing(error: CipherError) -> SecureError {
    match error {
        CipherError::UserPresenceRequired => SecureError::UserPresenceRequired,
        other => SecureError::Unavailable {
            source: io::Error::other(other),
        },
    }
}

#[must_use]
fn opening(error: CipherError) -> SecureError {
    match error {
        CipherError::UserPresenceRequired => SecureError::UserPresenceRequired,
        CipherError::KeyAbsent | CipherError::KeyInvalidated | CipherError::Tampered => {
            SecureError::Rejected {
                source: io::Error::new(io::ErrorKind::InvalidData, error),
            }
        },
        CipherError::Unavailable { .. } => SecureError::Unavailable {
            source: io::Error::other(error),
        },
    }
}

impl<C: KeystoreCipher> Sealer for KeystoreSealer<C> {
    fn seal(&self, plaintext: &[u8]) -> Result<Vec<u8>, SecureError> {
        let encrypted = self.encrypt(plaintext).map_err(sealing)?;
        let Ok(iv) = <&[u8; IV_LEN]>::try_from(encrypted.iv.as_slice()) else {
            return Err(SecureError::Unavailable {
                source: io::Error::other("the Keystore returned a nonce that is not 96 bits"),
            });
        };
        if encrypted.ciphertext.len() < TAG_LEN {
            return Err(SecureError::Unavailable {
                source: io::Error::other("the Keystore returned a ciphertext without its tag"),
            });
        }
        let mut sealed = Vec::with_capacity(HEADER_LEN + encrypted.ciphertext.len());
        sealed.extend_from_slice(self.key.magic());
        sealed.extend_from_slice(iv);
        sealed.extend_from_slice(&encrypted.ciphertext);
        Ok(sealed)
    }

    fn open(&self, ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>, SecureError> {
        if ciphertext.is_empty() {
            return Err(SecureError::Empty);
        }
        let Some(sealed) = ciphertext.strip_prefix(self.key.magic().as_slice()) else {
            return Err(SecureError::rejected(
                "not sealed under this app's Keystore key of this protection",
            ));
        };
        let Some((iv, body)) = sealed.split_first_chunk::<IV_LEN>() else {
            return Err(SecureError::rejected(
                "Keystore-sealed ciphertext is truncated",
            ));
        };
        if body.len() < TAG_LEN {
            return Err(SecureError::rejected(
                "Keystore-sealed ciphertext is truncated",
            ));
        }
        self.cipher
            .decrypt(&self.key, iv, self.aad(), body)
            .map_err(opening)
    }

    fn available(&self) -> bool {
        let sealed = match self.seal(PROBE) {
            Ok(sealed) => sealed,
            Err(e) => {
                tracing::warn!(error = %e, "the Keystore cannot seal for this app");
                return false;
            },
        };
        match self.open(&sealed) {
            Ok(opened) => opened.as_slice() == PROBE,
            Err(e) => {
                tracing::warn!(error = %e, "the Keystore cannot open what it sealed for this app");
                false
            },
        }
    }
}
