//! Signing-key infrastructure for systemprompt.io's federated JWT plane.
//!
//! [`TokenSigningKey`] is the deployment's token key — RSA, which signs RS256,
//! or Ed25519, which signs `EdDSA` — and can be generated, loaded from PKCS#8
//! PEM and persisted to PEM. [`TokenPublicKey`] is its public half. Both expose
//! a deterministic `kid` (SHA-256 of the DER-encoded `SubjectPublicKeyInfo`,
//! base64 URL-encoded, no padding). The accompanying [`jwks`] module turns the
//! public half into a JWKS document.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod jwks;
pub mod jwks_client;
pub mod rotation;
pub mod signing_keys;
pub mod token_key;
pub mod token_public_key;
pub mod verification;

pub use jwks::{EDDSA, ES256, Jwk, Jwks, RS256, VerificationKey, VerificationKeySet};
pub use jwks_client::{JwksClient, JwksClientError};
pub use rotation::{RotationMode, promote, stage};
pub use signing_keys::{SigningKeys, SigningKeysError, SigningKeysResult, retired_jwk};
pub use token_key::{Ed25519KeyPair, RsaKeyPair, SigningAlgorithm, TokenSigningKey};
pub use token_public_key::TokenPublicKey;
pub use verification::{RetiredJwk, TokenVerificationKeys, VerificationKeyring};

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("RSA key generation failed: {0}")]
    Generation(#[source] rsa::Error),
    #[error("PKCS#8 encoding failed: {0}")]
    Encode(#[source] rsa::pkcs8::Error),
    #[error("SPKI encoding failed: {0}")]
    EncodeSpki(#[source] rsa::pkcs8::spki::Error),
    #[error("PKCS#8 decoding failed: {0}")]
    Decode(#[source] rsa::pkcs8::Error),
    #[error("SPKI decoding failed: {0}")]
    DecodeSpki(#[source] rsa::pkcs8::spki::Error),
    #[error("RSA DER encoding failed: {0}")]
    Pkcs1Encode(#[source] rsa::pkcs1::Error),
    #[error("Ed25519 PKCS#8 encoding failed: {0}")]
    Ed25519Encode(#[source] ed25519_dalek::pkcs8::Error),
    #[error("Ed25519 PKCS#8 decoding failed: {0}")]
    Ed25519Decode(#[source] ed25519_dalek::pkcs8::Error),
    #[error("Ed25519 SPKI encoding failed: {0}")]
    Ed25519EncodeSpki(#[source] ed25519_dalek::pkcs8::spki::Error),
    #[error("Ed25519 SPKI decoding failed: {0}")]
    Ed25519DecodeSpki(#[source] ed25519_dalek::pkcs8::spki::Error),
    #[error("key algorithm {oid} cannot sign tokens: only RSA and Ed25519 keys are supported")]
    UnsupportedKeyAlgorithm { oid: rsa::pkcs8::ObjectIdentifier },
    #[error("JWK {kid} has key type {kty}, which is not a token key type")]
    UnsupportedJwk { kid: String, kty: String },
    #[error("JWK {kid} declares algorithm {alg}, which its key type does not sign")]
    JwkAlgorithmMismatch { kid: String, alg: String },
    #[error("JWK {kid} has no `{member}` member")]
    JwkMemberMissing { kid: String, member: &'static str },
    #[error("JWK {kid} member `{member}` is not base64url: {source}")]
    JwkMemberEncoding {
        kid: String,
        member: &'static str,
        #[source]
        source: base64::DecodeError,
    },
    #[error("JWK {kid} carries invalid RSA components: {source}")]
    JwkRsa {
        kid: String,
        #[source]
        source: rsa::Error,
    },
    #[error("JWK {kid} carries a {len}-byte Ed25519 key, not 32 bytes: {source}")]
    JwkEd25519Length {
        kid: String,
        len: usize,
        #[source]
        source: std::array::TryFromSliceError,
    },
    #[error("JWK {kid} carries an invalid Ed25519 key: {source}")]
    JwkEd25519 {
        kid: String,
        #[source]
        source: ed25519_dalek::SignatureError,
    },
    #[error("I/O error for {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
}
