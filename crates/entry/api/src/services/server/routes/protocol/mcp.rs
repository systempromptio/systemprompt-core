//! Mounts the MCP proxy under `/api/v1/mcp`.
//!
//! The proxy is served only when a member provides the MCP backends (sealed,
//! read here by the kernel) every proxied request is resolved and every
//! proxied tool call audited through; otherwise it is not mounted (404). It
//! defers to its handler (the OAuth challenge) with the MCP context under the
//! `mcp` rate scope and budget. The tool-execution lookup under
//! `/api/v1/mcp/executions` and the registry are the `mcp-http` member's
//! route sets, mounted with the admitted composition.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Router;
use systemprompt_extension::router::DynProxyBackendResolver;
use systemprompt_extension::{AuthzPolicy, ContextKind, RateBudget, RateLimit, RouteProtection};
use systemprompt_models::modules::ApiPaths;

use super::MountCtx;
use crate::services::middleware::{MountError, place};

pub(in crate::services::server::routes) fn mount_mcp(
    router: Router,
    mount: &MountCtx<'_>,
) -> Result<Router, MountError> {
    let Some(backends) = mount
        .composed
        .kernel
        .state()
        .find::<DynProxyBackendResolver>()
    else {
        return Ok(router);
    };
    let proxy = mount.protect(
        crate::routes::proxy::mcp::router(mount.ctx, Arc::clone(backends)),
        &RouteProtection::new(AuthzPolicy::deferred_to_handler(), ContextKind::Mcp)
            .with_rate_limit(RateLimit::new("mcp", RateBudget::Mcp)),
        ApiPaths::MCP_BASE,
    )?;
    Ok(place(router, ApiPaths::MCP_BASE, proxy))
}
