//! OAuth 2.0 / OIDC HTTP surface.
//!
//! Assembles the OAuth router ([`core`]) over the protocol [`endpoints`],
//! dynamic client management ([`client`], [`clients`]), [`discovery`] and
//! [`wellknown`] metadata, [`webauthn`] passkey flows, and the shared
//! [`OAuthHttpError`] response model ([`error`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod client;
pub mod clients;
pub mod cookie;
pub mod core;
pub mod discovery;
pub mod endpoints;
pub mod error;
pub mod extractors;
pub mod health;
pub mod internal;
pub mod responses;
pub mod routes;
pub mod webauthn;
pub mod wellknown;

pub use core::{OAuthRouteState, authenticated_router, public_router, revocation_router, router};
pub use error::{OAuthErrorCode, OAuthHttpError};
pub use health::*;
pub use routes::{authenticated_routes, public_routes, revocation_routes};
pub use wellknown::oauth_metadata_routes;
