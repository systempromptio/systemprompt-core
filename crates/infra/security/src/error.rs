//! Error types raised by the security infrastructure.
//!
//! Public APIs in this crate return `thiserror`-derived error enums:
//!
//! - [`AuthError`] — request validation, JWT decoding, claim extraction.
//! - [`JwtError`] — JWT minting (admin tokens, session tokens).
//! - [`ManifestSigningError`] — Ed25519 signing of bridge manifests.
//!
//! All three implement `std::error::Error` and can be composed into larger
//! `thiserror` enums via `#[from]`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::PluginId;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("missing authorization header")]
    MissingAuthorization,

    #[error("invalid JWT token: {0}")]
    InvalidToken(#[source] jsonwebtoken::errors::Error),

    #[error("missing session_id in token")]
    MissingSessionId,

    #[error("hook token: missing or non-`hook` audience")]
    HookAudienceMissing,

    #[error("hook token: required scope `{0}` not present")]
    HookScopeMissing(&'static str),

    #[error("hook token: missing `plugin_id` claim")]
    HookPluginIdMissing,

    #[error(
        "hook token: plugin_id `{actual}` in claim does not match request plugin_id `{expected}`"
    )]
    HookPluginIdMismatch {
        expected: PluginId,
        actual: PluginId,
    },

    #[error("token is signed with `{got}`, but its key signs `{expected}`")]
    UnsupportedAlgorithm { got: String, expected: String },

    #[error("audience policy is empty; token decoding requires at least one expected audience")]
    EmptyAudiencePolicy,

    #[error(
        "token pairs the `ui_session` claim or the `ui` audience with anything but exactly the \
         `ui` audience, a client_id, no purpose, no act chain and no browser session"
    )]
    UiSessionShape,

    #[error("token is missing `kid` header")]
    MissingKid,

    #[error("token `kid` `{kid}` does not match any known signing key")]
    UnknownKid { kid: String },

    #[error("issuer `{issuer}` is not trusted")]
    UntrustedIssuer { issuer: String },

    #[error("JWKS fetch failed for issuer `{issuer}`: {source}")]
    JwksFetch {
        issuer: String,
        #[source]
        source: crate::keys::JwksClientError,
    },

    #[error("token `act` delegation chain exceeds maximum depth of {max} (got {depth})")]
    ActChainTooDeep { depth: usize, max: usize },

    #[error("token is missing the `scope` claim")]
    MissingScope,

    #[error("token `sub` is not a valid user id: {0}")]
    InvalidSubject(#[source] systemprompt_identifiers::error::IdValidationError),

    #[error("token `user_type` claim `{claimed}` does not match permissions (derived `{derived}`)")]
    UserTypeMismatch {
        claimed: systemprompt_models::auth::UserType,
        derived: systemprompt_models::auth::UserType,
    },

    #[error("token verification failed: {0}")]
    Verification(#[source] systemprompt_models::auth::TokenError),

    #[error("token `typ` {got:?} is not the type this verifier accepts")]
    UnexpectedTokenType { got: Option<String> },

    #[error("MCP hop token lifetime of {seconds}s exceeds the permitted maximum")]
    McpHopLifetime { seconds: i64 },

    #[error("MCP hop token `sub` does not match its identity")]
    McpHopSubjectMismatch,
}

impl AuthError {
    #[must_use]
    pub fn is_issuer_mismatch(&self) -> bool {
        matches!(
            self,
            Self::InvalidToken(inner)
                if matches!(inner.kind(), jsonwebtoken::errors::ErrorKind::InvalidIssuer)
        )
    }
}

#[derive(Debug, Error)]
pub enum JwtError {
    #[error("jwt encoding failed: {0}")]
    Encoding(#[from] jsonwebtoken::errors::Error),

    #[error("token lifetime of {seconds}s is outside (0, MAX_TOKEN_LIFETIME]")]
    InvalidLifetime { seconds: i64 },
}

#[derive(Debug, Error)]
pub enum ManifestSigningError {
    #[error("jcs canonicalize: {0}")]
    Canonicalize(#[source] serde_json::Error),

    #[error("signing key missing after initialization")]
    KeyMissing,

    #[error("invalid base64 in {field}: {source}")]
    InvalidBase64 {
        field: &'static str,
        #[source]
        source: base64::DecodeError,
    },

    #[error("invalid ed25519 public key: {0}")]
    InvalidPublicKey(#[source] ed25519_dalek::SignatureError),

    #[error("{field} decoded to {actual} bytes, expected {expected}")]
    InvalidKeyLength {
        field: &'static str,
        expected: usize,
        actual: usize,
    },

    #[error("ed25519 signature verification failed")]
    SignatureInvalid,
}

pub type AuthResult<T> = Result<T, AuthError>;

pub type JwtResult<T> = Result<T, JwtError>;

pub type ManifestSigningResult<T> = Result<T, ManifestSigningError>;
