//! Two-phase rotation of the token key.
//!
//! [`stage`] generates the next key — always Ed25519, whatever the type of the
//! active key — and records it as staged: every verifier that boots with it
//! accepts tokens it signs, and the JWKS publishes it, but nothing signs with
//! it yet. Once every replica has restarted with the staged key, [`promote`]
//! makes it the signer and moves the outgoing key into the retired list, where
//! an RSA key keeps verifying its RS256 tokens until the overlap ends. Because
//! the new signer is already in every replica's verification set, no replica
//! ever meets a token signed by a key it does not know. A single-replica
//! deployment may run both steps back to back.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Duration, Utc};
use systemprompt_config::{PreviousSigningKey, SigningKeyState};

use crate::keys::TokenSigningKey;
use crate::keys::signing_keys::{SigningKeysError, SigningKeysResult};

/// How a promotion treats the outgoing key and the keys already retired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RotationMode {
    Overlap(Duration),
    Revoke,
}

pub fn stage(state: &SigningKeyState) -> SigningKeysResult<(TokenSigningKey, SigningKeyState)> {
    if let Some(pem) = &state.staged_private_pem {
        let staged = TokenSigningKey::from_pkcs8_pem(pem)?;
        return Err(SigningKeysError::AlreadyStaged {
            kid: staged.kid().to_owned(),
        });
    }
    let staged = TokenSigningKey::generate_ed25519()?;
    let next = SigningKeyState {
        active_private_pem: state.active_private_pem.clone(),
        staged_private_pem: Some(staged.to_pkcs8_pem()?),
        previous: state.previous.clone(),
    };
    Ok((staged, next))
}

pub fn promote(
    state: &SigningKeyState,
    mode: RotationMode,
    now: DateTime<Utc>,
) -> SigningKeysResult<(TokenSigningKey, SigningKeyState)> {
    let staged_pem = state
        .staged_private_pem
        .as_ref()
        .ok_or(SigningKeysError::NothingStaged)?;
    let promoted = TokenSigningKey::from_pkcs8_pem(staged_pem)?;
    let outgoing = TokenSigningKey::from_pkcs8_pem(&state.active_private_pem)?;
    let previous = match mode {
        RotationMode::Revoke => Vec::new(),
        RotationMode::Overlap(overlap) => {
            let mut kept: Vec<PreviousSigningKey> = state
                .previous
                .iter()
                .filter(|entry| {
                    now < entry.expires_at
                        && entry.kid != outgoing.kid()
                        && entry.kid != promoted.kid()
                })
                .cloned()
                .collect();
            kept.push(PreviousSigningKey {
                kid: outgoing.kid().to_owned(),
                public_pem: outgoing.public_key_pem()?,
                expires_at: now + overlap,
            });
            kept
        },
    };
    let next = SigningKeyState {
        active_private_pem: staged_pem.clone(),
        staged_private_pem: None,
        previous,
    };
    Ok((promoted, next))
}
