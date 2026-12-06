//! `/.well-known/*` endpoints owned by the API: the bridge discovery document.
//! The JWKS and app association documents are the `identity-http` member's.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod bridge;

use axum::Router;
use systemprompt_extension::LoaderError;
use systemprompt_runtime::AppContext;

pub fn wellknown_router(ctx: &AppContext) -> Result<Router, LoaderError> {
    bridge::bridge_discovery_router(ctx)
}
