//! Security infrastructure for systemprompt.io.
//!
//! Houses the request-level authentication primitives shared by the HTTP
//! API and the runtime layer:
//!
//! - Asymmetric signing key plane ([`keys`]) — the in-process `TokenAuthority`
//!   holds the active token key (RSA or Ed25519), exposes the public set for
//!   `/.well-known/jwks.json`, and caches federated JWKS documents under a
//!   bounded LRU with an HTTPS allowlist.
//! - JWT minting ([`jwt`]) for admin tokens and ([`session`]) for
//!   session-scoped tokens. Tokens are signed via `TokenAuthority` with the
//!   algorithm the active key's type fixes (RS256 or `EdDSA`) and carry a `kid`
//!   header; a header naming any other algorithm is rejected on validation.
//! - Token extraction ([`extraction`]) from `Authorization` headers, MCP proxy
//!   headers, and cookies.
//! - The kernel's request authenticator ([`request_auth`]):
//!   [`JwtRequestAuthenticator`] implements
//!   [`systemprompt_models::auth::RequestAuthenticator`], the one verifier
//!   every request-context extractor delegates to, with the session attestation
//!   predicate it and the session middleware share.
//! - Admin authority ([`authz`]): the admin principal the authenticator stamps
//!   on a verified administrator's context, and the `AdminAuthority` proof the
//!   estate-wide admin reads take.
//! - Request validation ([`auth`]) that turns those tokens into a
//!   [`systemprompt_models::execution::context::RequestContext`], resolving
//!   non-self-issued tokens against `profile.security.trusted_issuers` and
//!   propagating the RFC 8693 `act_chain` onto the per-request context.
//! - At-rest hashing ([`at_rest`]) — `hmac_sha256` / `hmac_sha256_hex` under
//!   the deployment `oauth_at_rest_pepper`, used to store refresh-token ids and
//!   authorisation codes as digests rather than plaintext.
//! - Google service-account credentials ([`google`]) — the RFC 7523 JWT-bearer
//!   exchange that turns a service-account key into a Google OAuth access
//!   token, with a process-wide token cache.
//! - Bridge manifest signing ([`manifest_signing`]) with Ed25519 keys.
//! - Lightweight scanner / bot detection ([`services`]).
//! - Upstream-credential plane ([`credential`]) — a stored secret is parsed
//!   once into a `ProviderCredential`, which answers for its own scope
//!   (project, region, principal) and its own auth header; [`google`] is one
//!   implementation of that model, not a credential story of its own.
//!
//! All public fallible APIs return typed errors from [`error`] and
//! [`credential::CredentialError`] — `anyhow` is not used in any public
//! signature.
//!
//! # Feature flags
//!
//! This crate has no Cargo features; everything compiles by default.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod at_rest;
pub mod auth;
pub mod authz;
pub mod conferred;
pub mod connector_grant;
pub mod credential;
pub mod error;
pub mod extraction;
pub mod google;
pub mod http;
pub mod jwt;
pub mod keys;
pub mod manifest_signing;
pub mod oauth_wire;
pub mod request_auth;
pub mod services;
pub mod session;

pub use at_rest::{AtRestHashError, hmac_sha256, hmac_sha256_hex};

pub use auth::{HookTokenValidator, ValidatedHookClaims};
pub use error::{
    AuthError, AuthResult, JwtError, JwtResult, ManifestSigningError, ManifestSigningResult,
};
pub use extraction::{
    CookieExtractionError, CookieExtractor, ExtractionMethod, HeaderExtractor,
    HeaderInjectionError, HeaderInjector, TokenExtractionError, TokenExtractor,
};
pub use jwt::{
    AdminTokenParams, DeploymentTokenAuthority, JwtService, extract_user_context,
    extract_user_context_for,
};
pub use request_auth::{
    JwtRequestAuthenticator, JwtRequestAuthenticatorParts, SessionAttestationError, attest_session,
};
pub use services::ScannerDetector;
pub use session::{SessionGenerator, SessionParams, ValidatedSessionClaims};
