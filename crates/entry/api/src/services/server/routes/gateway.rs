//! Gateway route mount: every admitted gateway declaration, the
//! `identity-http` bridge credential exchange and the `files-http` bridge
//! Drive feed under `/v1`. A gateway that cannot be built fails startup; a
//! node that does not admit the `gateway` member has no gateway operations
//! and mounts none of it, and a member that is not admitted contributes
//! nothing (404).
//!
//! [`protected_gateway`] places each part: every admitted gateway route with
//! the protection its admission resolved (the `gateway-http` inference and
//! bridge routes, their handlers verifying the gateway credential, and the
//! principal-bound routes behind the kernel's gateway verifier), the
//! credential exchange and the Drive feed each handler-verified by the gateway
//! credential with its own rate limit and bearer window. Every part arrives
//! behind the role gate, which refuses a remote role's credential outside its
//! own routes inside the part's rate limit. The parts are merged under the
//! `gateway` member's access log, which sits outside every limiter so a
//! refused request is still recorded.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use systemprompt_extension::router::DynGatewayOperations;
use systemprompt_extension::{LoaderError, RateBudget};
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::auth::DynRequestAuthenticator;
use systemprompt_models::modules::ApiPaths;

use super::RouteMountError;
use super::protocol::{Composed, MountCtx};
use crate::routes::gateway::drive_routes;
use crate::routes::gateway::registered::admitted_gateway_routes;
use crate::services::middleware::{
    MountLayers, gateway_protection, place, protect, role_gateway_gate,
};

pub fn protected_gateway(
    composed: Composed<'_>,
    layers: &MountLayers,
    gateway: &DynGatewayOperations,
    bridge_auth: Router,
) -> anyhow::Result<Router> {
    let Composed { admitted, kernel } = composed;
    let role_gate = layers.guards.gateway_role.clone().ok_or_else(|| {
        LoaderError::missing_provider::<DynRequestAuthenticator>(ExtensionId::new("users"))
    })?;
    let gated = |router: Router| role_gateway_gate(router, &role_gate);
    let base = ApiPaths::GATEWAY_BASE;
    let traffic = protect(
        gated(drive_routes(admitted, kernel)?),
        &gateway_protection("gateway", RateBudget::Gateway),
        layers,
        base,
    )?;
    let bridge_auth = protect(
        gated(bridge_auth),
        &gateway_protection("bridge_auth", RateBudget::BridgeAuth),
        layers,
        base,
    )?;
    let mut surface = traffic.merge(bridge_auth);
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
    identity_bridge_auth: Option<Router>,
) -> Result<Router, RouteMountError> {
    let Some(gateway) = gateway else {
        return Ok(router);
    };
    let surface = protected_gateway(
        mount.composed,
        mount.layers,
        gateway,
        identity_bridge_auth.unwrap_or_default(),
    )
    .map_err(|source| RouteMountError::initialization("gateway", source))?;
    Ok(place(router, ApiPaths::GATEWAY_BASE, surface))
}
