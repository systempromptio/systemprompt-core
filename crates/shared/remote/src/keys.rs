//! Static keys, and how people and the relay name them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use sha2::{Digest, Sha256};
use snow::params::DHChoice;
use snow::resolvers::{CryptoResolver, DefaultResolver};
use systemprompt_remote_wire::bytes::to_hex;
use systemprompt_remote_wire::ids::{PEER_ID_LENGTH, PeerId};

use crate::error::{RemoteError, RemoteResult};

pub const KEY_LENGTH: usize = 32;

/// An X25519 public key.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PublicKey([u8; KEY_LENGTH]);

impl PublicKey {
    pub const fn from_bytes(bytes: [u8; KEY_LENGTH]) -> Self {
        Self(bytes)
    }

    pub fn from_slice(bytes: &[u8]) -> Option<Self> {
        <[u8; KEY_LENGTH]>::try_from(bytes).ok().map(Self)
    }

    pub const fn as_bytes(&self) -> &[u8; KEY_LENGTH] {
        &self.0
    }

    pub fn peer_id(&self) -> PeerId {
        peer_id(self)
    }

    pub fn fingerprint(&self) -> String {
        fingerprint(self)
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey({})", fingerprint(self))
    }
}

/// An X25519 secret key; its `Debug` never shows the bytes.
#[expect(
    missing_copy_implementations,
    reason = "secret material is never copied implicitly"
)]
#[derive(Clone, PartialEq, Eq)]
pub struct SecretKey([u8; KEY_LENGTH]);

impl SecretKey {
    pub const fn from_bytes(bytes: [u8; KEY_LENGTH]) -> Self {
        Self(bytes)
    }

    pub fn from_slice(bytes: &[u8]) -> Option<Self> {
        <[u8; KEY_LENGTH]>::try_from(bytes).ok().map(Self)
    }

    pub const fn as_bytes(&self) -> &[u8; KEY_LENGTH] {
        &self.0
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey(..)")
    }
}

/// A static or ephemeral X25519 key pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPair {
    pub public: PublicKey,
    pub secret: SecretKey,
}

impl KeyPair {
    pub fn generate() -> RemoteResult<Self> {
        let mut secret = [0u8; KEY_LENGTH];
        fill_random(&mut secret)?;
        Self::from_secret(SecretKey(secret))
    }

    pub fn from_secret(secret: SecretKey) -> RemoteResult<Self> {
        let mut dh = DefaultResolver
            .resolve_dh(&DHChoice::Curve25519)
            .ok_or_else(|| RemoteError::handshake("no X25519 implementation"))?;
        dh.set(secret.as_bytes());
        let public = PublicKey::from_slice(dh.pubkey())
            .ok_or_else(|| RemoteError::handshake("public key is not 32 bytes"))?;
        Ok(Self { public, secret })
    }
}

pub fn fill_random(bytes: &mut [u8]) -> RemoteResult<()> {
    let mut rng = DefaultResolver
        .resolve_rng()
        .ok_or_else(|| RemoteError::handshake("no random source"))?;
    rng.try_fill_bytes(bytes)
        .ok()
        .ok_or_else(|| RemoteError::handshake("the random source failed"))
}

pub fn random_array<const N: usize>() -> RemoteResult<[u8; N]> {
    let mut bytes = [0u8; N];
    fill_random(&mut bytes)?;
    Ok(bytes)
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

// Why: what a person compares on both screens, the first 80 bits of SHA-256 in
// five groups of four hex digits.
pub fn fingerprint(key: &PublicKey) -> String {
    let hex = to_hex(&sha256(key.as_bytes())[..10]);
    hex.as_bytes()
        .chunks(4)
        .map(|group| String::from_utf8_lossy(group).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn peer_id(key: &PublicKey) -> PeerId {
    let mut bytes = [0u8; PEER_ID_LENGTH];
    bytes.copy_from_slice(&sha256(key.as_bytes())[..PEER_ID_LENGTH]);
    PeerId::from_bytes(bytes)
}

// Why: a public key of the small subgroup makes every Diffie-Hellman output
// zero; section 12.1 allows aborting on it.
pub fn is_low_order(key: &[u8]) -> bool {
    let Some(mut dh) = DefaultResolver.resolve_dh(&DHChoice::Curve25519) else {
        return true;
    };
    if key.len() != KEY_LENGTH {
        return true;
    }
    dh.set(&[1u8; KEY_LENGTH]);
    let mut shared = [0u8; KEY_LENGTH];
    dh.dh(key, &mut shared).is_err() || shared.iter().all(|byte| *byte == 0)
}
