//! Sealing on iOS: AES-256-GCM under a random key the app's Keychain holds
//! for this app id as a generic password item, created on the first seal and
//! never replaced.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::{fmt, io};

use parking_lot::Mutex;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::rand::{SecureRandom as _, SystemRandom};
use zeroize::{Zeroize as _, Zeroizing};

use super::keychain::{self, Insertion};
use crate::secure::{Sealer, SecureError};

const MAGIC: &[u8; 6] = b"spik1\0";
const HEADER_LEN: usize = MAGIC.len() + NONCE_LEN;
const ACCOUNT: &str = "aes-256-gcm";
const KEY_LEN: usize = 32;
const PROBE: &[u8] = b"sp-secure availability probe";
const MALFORMED: &str = "the keychain's sealing key is not a 256-bit key";
const KEY_ABSENT: &str = "this app's sealing key is not in the keychain";

/// Seals with an AES-256-GCM key the app's Keychain holds for this app id.
///
/// The key's item is named from the app id, so each brand and channel opens
/// only its own ciphertexts; the label is also the authenticated data.
pub struct KeychainSealer {
    label: String,
    key: Mutex<Option<LessSafeKey>>,
}

impl fmt::Debug for KeychainSealer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeychainSealer")
            .field("label", &self.label)
            .field("key_loaded", &self.key.lock().is_some())
            .finish()
    }
}

fn crypto(what: &'static str) -> SecureError {
    SecureError::Unavailable {
        source: io::Error::other(what),
    }
}

fn aead_key(bytes: &[u8]) -> Result<LessSafeKey, SecureError> {
    if bytes.len() != KEY_LEN {
        return Err(SecureError::rejected(MALFORMED));
    }
    UnboundKey::new(&AES_256_GCM, bytes)
        .map(LessSafeKey::new)
        .map_err(|_unspecified| SecureError::rejected(MALFORMED))
}

impl KeychainSealer {
    #[must_use]
    pub fn new(app_id: &str) -> Self {
        Self {
            label: format!("{app_id} sealing key"),
            key: Mutex::new(None),
        }
    }

    pub fn delete_key(&self) -> Result<(), SecureError> {
        let mut cached = self.key.lock();
        keychain::remove(&self.label, ACCOUNT).map_err(keychain::unavailable)?;
        *cached = None;
        drop(cached);
        Ok(())
    }

    fn load(&self) -> Result<Option<LessSafeKey>, SecureError> {
        keychain::read(&self.label, ACCOUNT)
            .map_err(keychain::unavailable)?
            .map(|bytes| aead_key(&bytes))
            .transpose()
    }

    fn load_or_create(&self) -> Result<LessSafeKey, SecureError> {
        if let Some(key) = self.load()? {
            return Ok(key);
        }
        let mut fresh = Zeroizing::new([0u8; KEY_LEN]);
        SystemRandom::new()
            .fill(fresh.as_mut_slice())
            .map_err(|_unspecified| crypto("no random bytes for a sealing key"))?;
        match keychain::add(&self.label, ACCOUNT, fresh.as_slice()).map_err(keychain::keystore)? {
            Insertion::Added => aead_key(fresh.as_slice()),
            Insertion::AlreadyPresent => self
                .load()?
                .ok_or_else(|| crypto("the sealing key was removed while it was being created")),
        }
    }

    fn with_key<T>(
        &self,
        create: bool,
        operate: impl FnOnce(&LessSafeKey) -> T,
    ) -> Result<T, SecureError> {
        let mut slot = self.key.lock();
        if slot.is_none() {
            *slot = if create {
                Some(self.load_or_create()?)
            } else {
                self.load()?
            };
        }
        slot.as_ref()
            .map(operate)
            .ok_or_else(|| SecureError::rejected(KEY_ABSENT))
    }
}

impl Sealer for KeychainSealer {
    fn seal(&self, plaintext: &[u8]) -> Result<Vec<u8>, SecureError> {
        let mut nonce = [0u8; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_unspecified| crypto("no random bytes for a nonce"))?;
        let mut sealed = Vec::with_capacity(HEADER_LEN + plaintext.len() + AES_256_GCM.tag_len());
        sealed.extend_from_slice(MAGIC);
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(plaintext);
        let (_, body) = sealed.split_at_mut(HEADER_LEN);
        let aad = Aad::from(self.label.as_bytes());
        let tag = self
            .with_key(true, |key| {
                key.seal_in_place_separate_tag(Nonce::assume_unique_for_key(nonce), aad, body)
            })
            .and_then(|sealing| sealing.map_err(|_unspecified| crypto("sealing failed")));
        match tag {
            Ok(tag) => {
                sealed.extend_from_slice(tag.as_ref());
                Ok(sealed)
            },
            Err(error) => {
                sealed.zeroize();
                Err(error)
            },
        }
    }

    fn open(&self, ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>, SecureError> {
        if ciphertext.is_empty() {
            return Err(SecureError::Empty);
        }
        let Some(sealed) = ciphertext.strip_prefix(MAGIC.as_slice()) else {
            return Err(SecureError::rejected("not a keychain-sealed ciphertext"));
        };
        let Some((nonce, body)) = sealed.split_first_chunk::<NONCE_LEN>() else {
            return Err(SecureError::rejected(
                "keychain-sealed ciphertext is truncated",
            ));
        };
        let mut opened = Zeroizing::new(body.to_vec());
        let aad = Aad::from(self.label.as_bytes());
        let plaintext_len = self
            .with_key(false, |key| {
                key.open_in_place(Nonce::assume_unique_for_key(*nonce), aad, &mut opened)
                    .map(|plaintext| plaintext.len())
            })?
            .map_err(|_unspecified| SecureError::rejected("the ciphertext does not open"))?;
        opened.truncate(plaintext_len);
        Ok(opened)
    }

    fn available(&self) -> bool {
        match self.seal(PROBE).and_then(|sealed| self.open(&sealed)) {
            Ok(opened) => opened.as_slice() == PROBE,
            Err(e) => {
                tracing::warn!(error = %e, "the keychain cannot seal and open for this app");
                false
            },
        }
    }
}
