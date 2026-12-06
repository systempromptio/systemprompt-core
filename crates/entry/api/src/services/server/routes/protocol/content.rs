//! The content-and-misc route group the server mounts itself: the admin
//! routes (CLI gateway and services bundle). One admin gate and the shared
//! `admin` rate scope cover the whole `/api/v1/admin` router; the scope is the
//! one the `identity-http` member's API-key set at `/api/v1/admin/api-keys`
//! draws on, so a caller has one admin budget across both. The content routes
//! and the short-link redirect are declared by the `content-http` extension;
//! the analytics and engagement routes by the `analytics-http` extension; the
//! marketplace routes by the `marketplace-http` extension; the services-tree
//! sync routes by the `cloud` member.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use systemprompt_extension::{AuthzPolicy, ContextKind, RateLimit, RouteGroup, SharedRateScope};
use systemprompt_models::modules::ApiPaths;

use super::{MountCtx, declare};
use crate::services::middleware::MountError;
use crate::services::server::routes::RouteMountError;

pub(crate) fn mount_content_and_misc(
    router: Router,
    mount: &MountCtx<'_>,
) -> Result<Router, RouteMountError> {
    Ok(mount_admin(router, mount)?)
}

fn mount_admin(router: Router, mount: &MountCtx<'_>) -> Result<Router, MountError> {
    mount.mount(
        router,
        declare(
            crate::routes::admin::router().with_state(mount.ctx.clone()),
            ApiPaths::ADMIN_BASE,
            AuthzPolicy::admin(),
            ContextKind::User,
            RouteGroup::ContentAndMisc,
        )
        .with_rate_limit(RateLimit::shared(SharedRateScope::Admin)),
    )
}
