//! The public half of the deployment's token keys, with rotation overlap.
//!
//! [`TokenVerificationKeys`] is the verify-only description of the keys a
//! token may be signed with: the active key, the staged key (rolled out to
//! every verifier before it is promoted to signer), and every retired key,
//! each valid for verification until its own `expires_at`. It holds no private
//! material, serialises to JSON, and is what a process that only verifies
//! tokens (an MCP subprocess, for one) receives in place of the signing PEM.
//! [`VerificationKeyring`] is the same set with each member bound, once, to its
//! decoding key and to the one algorithm its key type signs — RS256 for an RSA
//! key, `EdDSA` for an Ed25519 key — and is what every verifier consults by
//! `kid`.
//!
//! A retired key past its expiry is neither accepted nor published: from that
//! instant a token signed with it fails as an unknown `kid`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use jsonwebtoken::DecodingKey;
use serde::{Deserialize, Serialize};

use crate::keys::{Jwk, Jwks, KeyError, SigningAlgorithm, TokenPublicKey};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RetiredJwk {
    pub jwk: Jwk,
    pub expires_at: DateTime<Utc>,
}

impl RetiredJwk {
    #[must_use]
    pub fn is_live_at(&self, now: DateTime<Utc>) -> bool {
        now < self.expires_at
    }
}

/// The verify-only key set: the active, staged and retired token keys.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TokenVerificationKeys {
    pub active: Jwk,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staged: Option<Jwk>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retired: Vec<RetiredJwk>,
}

impl TokenVerificationKeys {
    pub fn retired_at(&self, now: DateTime<Utc>) -> impl Iterator<Item = &RetiredJwk> {
        self.retired
            .iter()
            .filter(move |retired| retired.is_live_at(now))
    }

    #[must_use]
    pub fn jwks_at(&self, now: DateTime<Utc>) -> Jwks {
        let mut keys = vec![self.active.clone()];
        keys.extend(self.staged.clone());
        keys.extend(self.retired_at(now).map(|retired| retired.jwk.clone()));
        Jwks { keys }
    }
}

#[derive(Clone)]
struct BoundKey {
    decoding: DecodingKey,
    algorithm: SigningAlgorithm,
}

impl BoundKey {
    fn of(jwk: &Jwk) -> Result<Self, KeyError> {
        let public = TokenPublicKey::from_jwk(jwk)?;
        Ok(Self {
            decoding: public.decoding_key(),
            algorithm: public.algorithm(),
        })
    }

    const fn resolved(&self) -> (&DecodingKey, SigningAlgorithm) {
        (&self.decoding, self.algorithm)
    }
}

/// [`TokenVerificationKeys`] with each member bound to its decoding key and
/// algorithm once.
#[derive(Clone)]
pub struct VerificationKeyring {
    keys: TokenVerificationKeys,
    active: BoundKey,
    staged: Option<BoundKey>,
    retired: Vec<BoundKey>,
}

impl std::fmt::Debug for VerificationKeyring {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VerificationKeyring")
            .field("keys", &self.keys)
            .finish_non_exhaustive()
    }
}

impl VerificationKeyring {
    pub fn new(keys: TokenVerificationKeys) -> Result<Self, KeyError> {
        let active = BoundKey::of(&keys.active)?;
        let staged = keys.staged.as_ref().map(BoundKey::of).transpose()?;
        let retired = keys
            .retired
            .iter()
            .map(|retired| BoundKey::of(&retired.jwk))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            keys,
            active,
            staged,
            retired,
        })
    }

    #[must_use]
    pub const fn keys(&self) -> &TokenVerificationKeys {
        &self.keys
    }

    #[must_use]
    pub fn key_for_kid_at(
        &self,
        kid: &str,
        now: DateTime<Utc>,
    ) -> Option<(&DecodingKey, SigningAlgorithm)> {
        if self.keys.active.kid == kid {
            return Some(self.active.resolved());
        }
        if let (Some(jwk), Some(key)) = (&self.keys.staged, &self.staged)
            && jwk.kid == kid
        {
            return Some(key.resolved());
        }
        self.keys
            .retired
            .iter()
            .zip(&self.retired)
            .find(|(retired, _)| retired.jwk.kid == kid && retired.is_live_at(now))
            .map(|(_, key)| key.resolved())
    }

    #[must_use]
    pub fn key_for_kid(&self, kid: &str) -> Option<(&DecodingKey, SigningAlgorithm)> {
        self.key_for_kid_at(kid, Utc::now())
    }

    #[must_use]
    pub fn decoding_key_for_kid_at(&self, kid: &str, now: DateTime<Utc>) -> Option<&DecodingKey> {
        self.key_for_kid_at(kid, now).map(|(key, _)| key)
    }

    #[must_use]
    pub fn decoding_key_for_kid(&self, kid: &str) -> Option<&DecodingKey> {
        self.decoding_key_for_kid_at(kid, Utc::now())
    }

    #[must_use]
    pub fn signing_algorithms(&self) -> Vec<SigningAlgorithm> {
        let mut algorithms: Vec<SigningAlgorithm> = std::iter::once(&self.active)
            .chain(&self.staged)
            .map(|key| key.algorithm)
            .collect();
        algorithms.sort_unstable();
        algorithms.dedup();
        algorithms
    }

    #[must_use]
    pub fn jwks(&self) -> Jwks {
        self.keys.jwks_at(Utc::now())
    }
}
