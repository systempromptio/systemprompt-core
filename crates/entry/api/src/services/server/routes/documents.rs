//! Mounts the live-page broker the `files-http` member's files surface
//! builds, and `/api/v1/internal/links`.
//!
//! The [`FilesSurface`](systemprompt_extension::router::FilesSurface) builds
//! the live-page broker under `/api/v1/documents/live-pages`. It is absent
//! when `files.documents.enabled` is off, when the live-page broker is not
//! provided, and when `files-http` is not admitted. The member's document,
//! upload, issue, folder and public-link routes are its own route sets.
//!
//! The member owns the handlers; this mount owns the broker's layering: the
//! router is protected with the user context and policy, wrapped in the
//! document download gate, and the wrapped router is declared handler-verified
//! by the download token with the shared documents rate scope outermost, so a
//! caller's live-page requests and document requests spend one budget.
//! Internal links authenticate by the MCP hop token they are presented, not a
//! session, and are served wherever managed MCP servers run, a worker included;
//! the `documents` member builds their router through its sealed
//! `DocumentsKernel`, and without that member they are not mounted (404).
//!
//! The live-page broker is one of the routes mounted behind the context
//! middleware that admits a person's UI session (the `ui` audience).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use systemprompt_extension::router::{
    DynFilesSurface, DynSubjectCharge, FilesRouteState, FilesRoutes,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, RateLimit, RouteGroup, RouteProtection,
    SharedRateScope,
};
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::modules::ApiPaths;

use super::RouteMountError;
use super::protocol::{MountCtx, declare};

const FILES_HTTP: &str = "files-http";

const LIVE_PAGES: &str = "/api/v1/documents/live-pages";

const DOCUMENTS_RATE: RateLimit = RateLimit::shared(SharedRateScope::Documents);

fn files_routes(mount: &MountCtx<'_>) -> Result<Option<FilesRoutes>, RouteMountError> {
    let owner = ExtensionId::new(FILES_HTTP);
    let kernel = mount.composed.kernel;
    let (Some(standing), Some(surface)) = (
        mount.composed.admitted.built().standing_of(&owner),
        kernel.state().find::<DynFilesSurface>(),
    ) else {
        return Ok(None);
    };
    surface
        .build(FilesRouteState {
            resolved: kernel.route_scoped(&owner, standing, &[]),
        })
        .map(Some)
        .map_err(|source| RouteMountError::initialization("files", source))
}

pub(super) fn mount_files(router: Router, mount: &MountCtx<'_>) -> Result<Router, RouteMountError> {
    let Some(FilesRoutes {
        live_pages: Some(live_pages),
    }) = files_routes(mount)?
    else {
        return Ok(router);
    };
    let user_gate = RouteProtection::new(AuthzPolicy::user(), ContextKind::UserUi);
    let gated = live_pages.gate(|routes| mount.protect(routes, &user_gate, LIVE_PAGES))?;
    Ok(mount.mount(
        router,
        declare(
            gated,
            LIVE_PAGES,
            AuthzPolicy::handler_verified(HandlerVerifier::DocumentDownloadToken),
            ContextKind::HandlerResolved,
            RouteGroup::ContentAndMisc,
        )
        .with_rate_limit(DOCUMENTS_RATE),
    )?)
}

pub(super) fn mount_internal_links(
    router: Router,
    mount: &MountCtx<'_>,
) -> Result<Router, RouteMountError> {
    if !crate::services::server::boot_steps::documents_enabled(mount.ctx) {
        return Ok(router);
    }
    let Some(documents) = crate::services::server::boot_steps::documents_kernel(mount.ctx) else {
        tracing::info!(
            reason = "documents_member_not_admitted",
            "Internal link routes not mounted"
        );
        return Ok(router);
    };
    let per_second = mount
        .ctx
        .kernel()
        .state()
        .get::<std::sync::Arc<systemprompt_manifest::Config>>()?
        .rate_limits
        .content_per_second;
    let throttle = mount
        .layers
        .limits
        .subject_throttle(per_second)
        .map(|throttle| -> DynSubjectCharge { throttle });
    let links = documents
        .internal_links(&mount.ctx.kernel().resolved(), throttle)
        .map_err(|source| RouteMountError::initialization("internal_links", source))?;
    Ok(mount.mount(
        router,
        declare(
            links,
            ApiPaths::INTERNAL_LINKS,
            AuthzPolicy::handler_verified(HandlerVerifier::McpHopToken),
            ContextKind::HandlerResolved,
            RouteGroup::InternalLinks,
        ),
    )?)
}
