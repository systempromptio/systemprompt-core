//! LLM gateway mount: what the kernel places around the gateway route
//! declarations.
//!
//! Every gateway route is a member's admitted gateway declaration
//! ([`registered`]): the `gateway-http` inference, model catalogue, bridge,
//! principal-bound and release routes at the own-prefixes claim, and each
//! capability's routes at its gateway path conferral. The server protects each
//! route with its admitted spec and merges it inside the access log the
//! `gateway` member's operations layer on. Every route arrives behind the
//! role gate
//! ([`role_gateway_gate`](crate::services::middleware::role_gateway_gate)),
//! which reads an API key's purpose only from the lookup the holder of the
//! gateway root prefix provides (the same
//! [`RoleGatewayGate`](crate::services::middleware::RoleGatewayGate) the
//! `GatewayRoleGate` protection layer applies), so
//! a remote role's credential is refused on the gateway surface outside its
//! own routes. The credential exchange `identity-http` builds is placed the
//! same way under its own rate scope.
//!
//! The bridge Drive routes are the
//! [`DriveSurface`](systemprompt_extension::router::DriveSurface) of the
//! member the reservation table names as holder of the Drive prefixes
//! (`files-http`), built with that member's route-scoped state: they hold the
//! `DynDriveTokens` view the `documents` member confers on `files-http`,
//! never the token authority. They are mounted when that member is admitted
//! with core standing and the document store is enabled.
//!
//! [`gateway_operations`] reads the `gateway` member's sealed
//! [`GatewayOperations`](systemprompt_extension::router::GatewayOperations);
//! their presence is the one test of whether the gateway is composed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod registered;

use axum::Router;
use systemprompt_extension::router::{DynDriveSurface, DynGatewayOperations, FilesSurfaceError};
use systemprompt_extension::{Admitted, StandingTag};
use systemprompt_identifiers::ExtensionId;
use systemprompt_provider_contracts::DependencyProvider;
use systemprompt_runtime::Kernel;

const DRIVE_PREFIX: &str = "/bridge/drive/manifest";

fn core_holder(admitted: &Admitted, prefix: &str) -> Option<ExtensionId> {
    admitted
        .reservations()
        .gateway_prefix_owner(prefix)
        .map(ExtensionId::new)
        .filter(|owner| admitted.built().standing_of(owner) == Some(StandingTag::Core))
}

pub(crate) fn drive_routes(
    admitted: &Admitted,
    kernel: &Kernel,
) -> Result<Router, FilesSurfaceError> {
    let (Some(owner), Some(surface)) = (
        core_holder(admitted, DRIVE_PREFIX),
        kernel.state().find::<DynDriveSurface>(),
    ) else {
        return Ok(Router::new());
    };
    Ok(surface
        .build(&kernel.route_scoped(&owner, StandingTag::Core, &[]))?
        .unwrap_or_default())
}

pub(crate) fn provided_by<T: Send + Sync + 'static>(
    kernel: &Kernel,
    owner: &str,
) -> Result<(), DependencyProvider> {
    match kernel.state().provider_of::<T>() {
        Some(DependencyProvider::Extension(id)) if id.as_str() == owner => Ok(()),
        Some(other) => Err(other.clone()),
        None => Err(DependencyProvider::Host),
    }
}

pub fn gateway_operations(kernel: &Kernel) -> Option<DynGatewayOperations> {
    kernel.state().find::<DynGatewayOperations>().cloned()
}
