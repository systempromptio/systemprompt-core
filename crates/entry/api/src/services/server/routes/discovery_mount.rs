//! Mounting the kernel's discovery, probe and detailed-health routes and the
//! provider requirement they share.
//!
//! The kernel serves the `/api/v1` and `/api/v1/core` discovery documents,
//! the health documents and the probes. The `/api/v1/agents` and
//! `/api/v1/mcp` discovery documents are the `agent-http` and `mcp-http`
//! members' route sets, and every well-known document is a member's.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::RouteMountError;
use super::mount_ctx::{MountCtx, declare};
use axum::Router;
use systemprompt_extension::reserved::WEB_ROOT_BASE_PATH;
use systemprompt_extension::{AuthzPolicy, ContextKind, LoaderError, RouteGroup};
use systemprompt_identifiers::ExtensionId;

pub(super) fn mount_discovery(
    mut router: Router,
    mount: &MountCtx<'_>,
) -> Result<Router, RouteMountError> {
    let ctx = mount.ctx;
    let serves = mount.serves;
    if serves(RouteGroup::Discovery) {
        router = mount.mount(
            router,
            declare(
                super::super::builder::discovery_router(ctx)?,
                WEB_ROOT_BASE_PATH,
                AuthzPolicy::public(),
                ContextKind::Public,
                RouteGroup::Discovery,
            ),
        )?;
    }
    if serves(RouteGroup::Probes) {
        router = mount.mount(
            router,
            declare(
                super::super::builder::probes_router(ctx)?,
                WEB_ROOT_BASE_PATH,
                AuthzPolicy::public(),
                ContextKind::Public,
                RouteGroup::Probes,
            ),
        )?;
    }
    if serves(RouteGroup::AuthenticatedDiscovery) {
        router = mount.mount(
            router,
            declare(
                super::super::builder::authenticated_discovery_router(ctx)?,
                WEB_ROOT_BASE_PATH,
                AuthzPolicy::authenticated(),
                ContextKind::User,
                RouteGroup::AuthenticatedDiscovery,
            ),
        )?;
    }
    Ok(router)
}

pub(super) fn require_provider<T: std::any::Any>(
    extension: &str,
    provider: Option<T>,
) -> Result<T, LoaderError> {
    provider.ok_or_else(|| LoaderError::missing_provider::<T>(ExtensionId::new(extension)))
}
