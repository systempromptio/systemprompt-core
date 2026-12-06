//! Gateway route mount: every admitted gateway declaration under `/v1`.
//!
//! A gateway that cannot be built fails startup; a node that does not admit the
//! `gateway` member has no gateway operations and mounts none of it, and a
//! member that is not admitted contributes nothing (404).
//!
//! [`protected_gateway`] places every admitted gateway route with the
//! protection its admission resolved: the `gateway-http` inference, bridge and
//! release routes and the `identity-http` credential exchange, their handlers
//! verifying the gateway credential, the principal-bound routes behind the
//! kernel's gateway verifier, and the `files-http` bridge Drive feed. Every
//! route arrives behind the role gate, which refuses a remote role's
//! credential outside its own routes inside the route's rate limit. The routes
//! are merged under the `gateway` member's access log, which sits outside
//! every limiter so a refused request is still recorded.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use systemprompt_extension::LoaderError;
use systemprompt_extension::router::DynGatewayOperations;
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::auth::DynRequestAuthenticator;
use systemprompt_models::modules::ApiPaths;

use super::RouteMountError;
use super::mount_ctx::{Composed, MountCtx};
use crate::routes::gateway::registered::admitted_gateway_routes;
use crate::services::middleware::{MountLayers, place, protect, role_gateway_gate};

pub fn protected_gateway(
    composed: Composed<'_>,
    layers: &MountLayers,
    gateway: &DynGatewayOperations,
) -> anyhow::Result<Router> {
    let Composed { admitted, kernel } = composed;
    let role_gate = layers.guards.gateway_role.clone().ok_or_else(|| {
        LoaderError::missing_provider::<DynRequestAuthenticator>(ExtensionId::new("users"))
    })?;
    let gated = |router: Router| role_gateway_gate(router, &role_gate);
    let base = ApiPaths::GATEWAY_BASE;
    let mut surface = Router::new();
    for group in admitted_gateway_routes(admitted, kernel, &role_gate.authenticator)? {
        surface = surface.merge(protect(
            gated(group.router),
            &group.protection,
            layers,
            base,
        )?);
    }
    Ok(gateway.access_log(&kernel.resolved(), surface)?)
}

pub(super) fn mount_gateway_routes(
    router: Router,
    mount: &MountCtx<'_>,
    gateway: Option<&DynGatewayOperations>,
) -> Result<Router, RouteMountError> {
    let Some(gateway) = gateway else {
        return Ok(router);
    };
    let surface = protected_gateway(mount.composed, mount.layers, gateway)
        .map_err(|source| RouteMountError::initialization("gateway", source))?;
    Ok(place(router, ApiPaths::GATEWAY_BASE, surface))
}
