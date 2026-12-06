//! `systemprompt-identity-entry` — the identity entry surface.
//!
//! The `http` feature carries the identity routes: OAuth 2.0 / OIDC, SSO, the
//! caller's own session revocation and admin API-key management
//! ([`http`]). The crate's composition member ([`extension`]) contributes
//! the OAuth, SSO, session and passkey-link routes as route sets and the rest
//! through an
//! [`IdentitySurface`](systemprompt_oauth_issuance::surface::IdentitySurface)
//! the API mount builds and layers, so the API server does not name this
//! crate. The `cli` feature carries the `admin users`, `admin keys` and
//! `admin bridge` command groups ([`cli`]), contributed by the same member.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "cli")]
pub mod cli;
pub mod extension;
#[cfg(feature = "http")]
pub mod http;
