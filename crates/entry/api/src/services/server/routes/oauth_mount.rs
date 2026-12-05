//! Builds the routers the `identity-http` member's identity surface hands
//! the API.
//!
//! The
//! [`IdentitySurface`](systemprompt_oauth_issuance::surface::IdentitySurface)
//! builds the OAuth discovery documents, which are merged into the well-known
//! router, the admin API-key routes and the bridge credential exchange.
//!
//! API-key management is nested at `/api-keys` inside the server's admin
//! router (`/api/v1/admin`), so it shares that router's admin gate and its
//! one per-caller `admin` throttle. The member's OAuth, SSO, session and
//! passkey-link routes are its own route sets, mounted with the admitted
//! composition.
//!
//! Every router the surface builds is absent (404) when `identity-http` is
//! not admitted. When it is admitted, boot is refused with a typed
//! `IdentityMountError` if the identity surface is absent or was provided by
//! any member other than `identity-http`, or if the SSO providers are absent or
//! were built by any member other than `identity`, the slot's opener. Both are
//! read by type from the unscoped kernel state, so their provider is checked
//! rather than assumed: an install member cannot stand in for either.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Router;
use systemprompt_extension::MissingDependency;
use systemprompt_identifiers::ExtensionId;
use systemprompt_oauth_issuance::contract::SsoProviders;
use systemprompt_oauth_issuance::surface::{DynIdentitySurface, IdentityRoutes};
use systemprompt_provider_contracts::DependencyProvider;

use super::RouteMountError;
use super::protocol::MountCtx;
use crate::routes::gateway::provided_by;

const IDENTITY_HTTP: &str = "identity-http";

#[derive(Debug, thiserror::Error)]
pub(crate) enum IdentityMountError {
    #[error("identity-http is admitted but provides no identity surface")]
    MissingSurface,
    #[error("the identity surface is provided by {provider}, not identity-http")]
    ForeignSurface { provider: DependencyProvider },
    #[error("identity-http is admitted but the SSO slot was never built")]
    MissingSsoSlot(#[source] MissingDependency),
    #[error("the SSO providers are built by {provider}, not the identity member")]
    ForeignSsoSlot { provider: DependencyProvider },
}

const SSO_SLOT_OWNER: &str = "identity";

pub(super) fn identity_routes(
    mount: &MountCtx<'_>,
) -> Result<Option<IdentityRoutes>, RouteMountError> {
    build_identity_routes(mount.composed.admitted, mount.composed.kernel)
}

pub(crate) fn identity_bridge_auth(
    _ctx: &systemprompt_runtime::AppContext,
    admitted: &systemprompt_extension::Admitted,
    kernel: &systemprompt_runtime::Kernel,
) -> Result<Option<Router>, RouteMountError> {
    Ok(build_identity_routes(admitted, kernel)?.map(|routes| routes.bridge_auth))
}

fn build_identity_routes(
    admitted: &systemprompt_extension::Admitted,
    kernel: &systemprompt_runtime::Kernel,
) -> Result<Option<IdentityRoutes>, RouteMountError> {
    let owner = ExtensionId::new(IDENTITY_HTTP);
    let Some(standing) = admitted.built().standing_of(&owner) else {
        return Ok(None);
    };
    let refused = |source: IdentityMountError| RouteMountError::initialization("identity", source);
    let surface = kernel
        .state()
        .find::<DynIdentitySurface>()
        .ok_or_else(|| refused(IdentityMountError::MissingSurface))?;
    provided_by::<DynIdentitySurface>(kernel, IDENTITY_HTTP)
        .map_err(|provider| refused(IdentityMountError::ForeignSurface { provider }))?;
    kernel
        .resolved()
        .get::<Arc<SsoProviders>>()
        .map_err(|source| refused(IdentityMountError::MissingSsoSlot(source)))?;
    provided_by::<Arc<SsoProviders>>(kernel, SSO_SLOT_OWNER)
        .map_err(|provider| refused(IdentityMountError::ForeignSsoSlot { provider }))?;
    surface
        .build(&kernel.route_scoped(&owner, standing, &[]))
        .map(Some)
        .map_err(|source| RouteMountError::initialization("identity", source))
}
