//! The signatures a [`super::SignedManifestEnvelope`] carries and the key id
//! that names the key behind each one.
//!
//! The key id is shared by the gateway that seals a manifest and the bridge
//! that verifies it, so both derive it here: the first 16 lowercase hex
//! characters of the SHA-256 digest of the raw public key bytes.
//!
//! [`pinned_ed25519_signatures`] is the one selection rule every verifier
//! applies before checking bytes: the list must be non-empty, and the entries
//! a verifier checks are exactly the Ed25519 ones under the pinned key's id.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const KEY_ID_HEX_CHARS: usize = 16;

/// The algorithm of one envelope signature.
///
/// An algorithm this build does not know deserialises as `Unknown`, so a
/// gateway can add a signature under a new algorithm without breaking the
/// envelope parse of an older verifier, which skips the entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ManifestSigAlg {
    #[serde(rename = "ed25519")]
    Ed25519,
    #[serde(rename = "unknown")]
    #[serde(other)]
    Unknown,
}

/// One detached signature over the envelope payload, naming its algorithm and
/// the key id of the key that made it. `sig_b64` is standard base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvelopeSignature {
    pub alg: ManifestSigAlg,
    pub key_id: String,
    pub sig_b64: String,
}

/// Why an envelope offers no signature a verifier can check under its pinned
/// key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PinnedSignatureError {
    #[error("the envelope carries no signature list")]
    NoSignatures,
    #[error("the envelope carries no ed25519 signature from the pinned key {key_id}")]
    MissingPinned { key_id: String },
}

pub fn pinned_ed25519_signatures<'a>(
    signatures: &'a [EnvelopeSignature],
    pubkey_b64: &str,
) -> Result<Vec<&'a EnvelopeSignature>, PinnedSignatureError> {
    if signatures.is_empty() {
        return Err(PinnedSignatureError::NoSignatures);
    }
    let key_id = key_id_for_pubkey(pubkey_b64);
    let pinned: Vec<&EnvelopeSignature> = signatures
        .iter()
        .filter(|entry| entry.alg == ManifestSigAlg::Ed25519 && entry.key_id == key_id)
        .collect();
    if pinned.is_empty() {
        return Err(PinnedSignatureError::MissingPinned { key_id });
    }
    Ok(pinned)
}

#[must_use]
pub fn key_id_for_pubkey(pubkey_b64: &str) -> String {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(pubkey_b64)
        .unwrap_or_else(|_e| pubkey_b64.as_bytes().to_vec());
    let digest = hex::encode(Sha256::digest(&raw));
    digest[..KEY_ID_HEX_CHARS].to_owned()
}
