//! The routes a remote role's credential reaches.
//!
//! A credential whose caller purpose is a remote role's
//! (`remote-session:<context id>`) is its owner's token bound to one
//! session. It reaches only what the role needs to sign in and work: the
//! bridge discovery document, its sign-in exchange and capabilities, the
//! bridge reads that name the signed-in account and its profile, the
//! governance hooks that check its own tool calls, and health. Model calls
//! go through the gateway, which authenticates by its own means outside this
//! gate; the session's ingest and control travel over the role's standard
//! streams, not HTTP. Every other route refuses it, whatever the owner's
//! permissions, so a role cannot issue an API key, read another session or
//! decide a held call.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::modules::ApiPaths;

use super::path_under;

pub const ROLE_ROUTES: [&str; 11] = [
    ApiPaths::WELLKNOWN_BRIDGE,
    ApiPaths::BRIDGE_AUTH_PAT,
    ApiPaths::BRIDGE_AUTH_SESSION_PAT,
    ApiPaths::BRIDGE_AUTH_CAPABILITIES,
    ApiPaths::BRIDGE_PUBKEY,
    ApiPaths::BRIDGE_MANIFEST,
    ApiPaths::BRIDGE_WHOAMI,
    ApiPaths::BRIDGE_PROFILE,
    ApiPaths::PUBLIC_HOOKS,
    ApiPaths::HEALTH,
    ApiPaths::HEALTH_ROOT,
];

#[must_use]
pub fn role_may_reach(path: &str) -> bool {
    ROLE_ROUTES.iter().any(|route| path_under(path, route))
}
