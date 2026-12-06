//! The protection layers [`super::protect`] applies, innermost first: the
//! gateway role gate, the managed consumer's origin guard, the body limit and
//! inner protection layers,
//! the rate limit and bearer window, the context middleware and authorization
//! gate, and the outer protection layers with the frame-options stamp.
//!
//! A rate limit naming a shared scope draws on the scope's one throttle,
//! which every mount naming the scope shares; any other rate limit builds a
//! throttle for the group it protects.
//!
//! The inner layers end with the two that read the request context the
//! context middleware builds: the role hold (`role_hold::refuse_unmapped`)
//! inside the session cookie's same-origin scope. Both are route layers, so
//! each reads the matched route and a route's step-up stays inside them.
//!
//! A declared body limit is enforced twice: `DefaultBodyLimit` for the
//! `Json`/`Bytes` extractors, and [`limit_streamed`] for every reader of
//! the raw body, which refuses a declared `Content-Length` above the limit
//! with `413` before the handler runs and bounds a streamed body so a read
//! past the limit fails.
//!
//! [`user_checked`] applies the token gate's inner user protection to one
//! route's service (the request-context layers inside the context middleware
//! and authorization gate, in the order [`super::protect`] applies them) for a
//! set whose gate lets a marked request past that protection;
//! [`user_checkable`] admits only an inner protection it applies whole.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Request};
use axum::http::StatusCode;
use axum::http::header::CONTENT_LENGTH;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::MethodRouter;
use systemprompt_extension::router::role_hold::refuse_unmapped;
use systemprompt_extension::{AuthzPolicy, ContextKind, ProtectionLayer, RouteProtection};
use systemprompt_models::api::ApiError;

use super::guards::same_origin_scope;
use super::{MountError, MountLayers};
use crate::services::middleware::authz::authz_gate;
use crate::services::middleware::rate_limit::{
    ContextLayer, LayerReach, RateWindow, RouterExt, layer_with,
};
use crate::services::middleware::role_reach::refuse_role;

pub(super) fn inner_layers(
    mut router: Router,
    protection: &RouteProtection,
    layers: &MountLayers,
    base_path: &'static str,
    reach: LayerReach,
) -> Result<Router, MountError> {
    if protection
        .layers
        .contains(&ProtectionLayer::GatewayRoleGate)
    {
        let gate = layers
            .guards
            .gateway_role
            .clone()
            .ok_or(MountError::GuardUnavailable {
                base_path,
                layer: ProtectionLayer::GatewayRoleGate,
            })?;
        router = layer_with(
            router,
            reach,
            axum::middleware::from_fn(move |request, next| {
                refuse_role(gate.clone(), request, next)
            }),
        );
    }
    if protection.layers.contains(&ProtectionLayer::ConsumerOrigin) {
        let guard = layers
            .guards
            .consumer_origin
            .clone()
            .ok_or(MountError::GuardUnavailable {
                base_path,
                layer: ProtectionLayer::ConsumerOrigin,
            })?;
        router = layer_with(
            router,
            reach,
            axum::middleware::from_fn(move |request, next| guard.clone().protect(request, next)),
        );
    }
    if let Some(bytes) = protection.body_limit {
        router = layer_with(router, reach, DefaultBodyLimit::max(bytes));
        router = layer_with(
            router,
            reach,
            axum::middleware::from_fn(move |request, next| limit_streamed(bytes, request, next)),
        );
    }
    if protection
        .layers
        .contains(&ProtectionLayer::RefuseFileManagedClientWrites)
    {
        let guard = layers
            .guards
            .client_writes
            .clone()
            .ok_or(MountError::GuardUnavailable {
                base_path,
                layer: ProtectionLayer::RefuseFileManagedClientWrites,
            })?;
        router = layer_with(
            router,
            reach,
            axum::middleware::from_fn(move |request, next| guard.clone().refuse(request, next)),
        );
    }
    Ok(request_context_layers(router, protection))
}

fn request_context_layers(mut router: Router, protection: &RouteProtection) -> Router {
    if protection.layers.contains(&ProtectionLayer::RoleHold) {
        router = layer_with(
            router,
            LayerReach::Routes,
            axum::middleware::from_fn(refuse_unmapped),
        );
    }
    if protection
        .layers
        .contains(&ProtectionLayer::SameOriginActorScope)
    {
        router = layer_with(
            router,
            LayerReach::Routes,
            axum::middleware::from_fn(same_origin_scope),
        );
    }
    router
}

pub(super) fn user_checkable(protection: &RouteProtection) -> bool {
    protection.rate_limit.is_none()
        && protection.body_limit.is_none()
        && protection.frame_options.is_none()
        && protection
            .layers
            .iter()
            .all(|layer| layer.reads_request_context())
}

pub(super) fn user_checked(
    mut route: MethodRouter,
    protection: &RouteProtection,
    layers: &MountLayers,
) -> MethodRouter {
    if protection.layers.contains(&ProtectionLayer::RoleHold) {
        route = route.layer(axum::middleware::from_fn(refuse_unmapped));
    }
    if protection
        .layers
        .contains(&ProtectionLayer::SameOriginActorScope)
    {
        route = route.layer(axum::middleware::from_fn(same_origin_scope));
    }
    let policy = protection.policy;
    match protection.context {
        ContextKind::Public => context_checked(route, layers.public, policy),
        ContextKind::User => context_checked(route, layers.user.clone(), policy),
        ContextKind::UserUi => context_checked(route, layers.user_ui.clone(), policy),
        ContextKind::A2a => context_checked(route, layers.a2a.clone(), policy),
        ContextKind::Mcp => context_checked(route, layers.mcp.clone(), policy),
        ContextKind::HandlerResolved => route,
    }
}

fn context_checked<L: ContextLayer>(
    route: MethodRouter,
    auth: L,
    policy: AuthzPolicy,
) -> MethodRouter {
    let gated: MethodRouter = route.layer(axum::middleware::from_fn(move |request, next| {
        authz_gate(policy, request, next)
    }));
    gated.layer(axum::middleware::from_fn(move |request, next| {
        auth.clone().handle(request, next)
    }))
}

pub(super) fn rate_limited(
    mut router: Router,
    protection: &RouteProtection,
    layers: &MountLayers,
    base_path: &'static str,
    reach: LayerReach,
) -> Result<Router, MountError> {
    let Some(rate_limit) = protection.rate_limit else {
        return Ok(router);
    };
    let per_second = rate_limit.budget.per_second(layers.limits.config());
    router = match rate_limit.shared_scope {
        Some(shared) => router.with_shared_rate_limit_reaching(&layers.limits, shared, reach),
        None => router
            .with_rate_limit_reaching(&layers.limits, per_second, rate_limit.scope, reach)
            .map_err(|source| MountError::RateLimit {
                base_path,
                source: Box::new(source),
            })?,
    };
    if rate_limit.bearer_window {
        let jwt = layers
            .bearer
            .as_ref()
            .ok_or(MountError::BearerWindowUnavailable { base_path })?;
        router = router.with_bearer_window_reaching(
            &layers.limits,
            jwt,
            RateWindow {
                per_second,
                scope: rate_limit.scope,
            },
            reach,
        );
    }
    Ok(router)
}

pub(super) fn authenticated(
    router: Router,
    protection: &RouteProtection,
    layers: &MountLayers,
    reach: LayerReach,
) -> Router {
    let policy = protection.policy;
    match protection.context {
        ContextKind::Public => router.with_auth_reaching(layers.public, policy, reach),
        ContextKind::User => router.with_auth_reaching(layers.user.clone(), policy, reach),
        ContextKind::UserUi => router.with_auth_reaching(layers.user_ui.clone(), policy, reach),
        ContextKind::A2a => router.with_auth_reaching(layers.a2a.clone(), policy, reach),
        ContextKind::Mcp => router.with_auth_reaching(layers.mcp.clone(), policy, reach),
        ContextKind::HandlerResolved => router,
    }
}

pub(super) fn outer_layers(
    mut router: Router,
    protection: &RouteProtection,
    layers: &MountLayers,
    base_path: &'static str,
    reach: LayerReach,
) -> Result<Router, MountError> {
    if protection.layers.contains(&ProtectionLayer::SiteAuth) {
        let guard = layers
            .guards
            .site_auth
            .clone()
            .ok_or(MountError::GuardUnavailable {
                base_path,
                layer: ProtectionLayer::SiteAuth,
            })?;
        router = layer_with(
            router,
            reach,
            axum::middleware::from_fn(move |request, next| guard.clone().gate(request, next)),
        );
    }

    if let Some(frame_options) = protection.frame_options {
        router = layer_with(
            router,
            reach,
            axum::middleware::from_fn(move |request, next| {
                systemprompt_extension::stamp_frame_options(frame_options, request, next)
            }),
        );
    }

    Ok(router)
}

async fn limit_streamed(limit: usize, request: Request, next: Next) -> Response {
    let declared = request
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok());
    if declared.is_some_and(|length| length > u64::try_from(limit).unwrap_or(u64::MAX)) {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            axum::Json(ApiError::payload_too_large(format!(
                "request body exceeds {limit} bytes"
            ))),
        )
            .into_response();
    }
    let request = request.map(|body| Body::new(http_body_util::Limited::new(body, limit)));
    next.run(request).await
}
