//! The plan the enumerating mount applies to the routes of one admitted set,
//! and the mount of a set's routes grouped by equal protection.
//!
//! A route's step-up is applied innermost on that route alone, where the hand
//! mount placed it on the method router, and so is a named body limit, so
//! routes whose plans differ only in the step-up or in a named body limit stay
//! in one group and share one rate-limit bucket. The layers
//! that read the request context (`ProtectionLayer::reads_request_context`)
//! ride the token gate's inner user protection when the set selects a gate,
//! and the route's own protection otherwise: either way inside the user
//! protection that builds the context and outside the step-up. A request the
//! member's gate has marked as verified (`SetWraps::token_mark`) passes the
//! inner user protection: the mount routes it to the set's routes as they
//! stand inside that protection, so it meets every layer the outer
//! protection and the route itself carry. It also skips the set's layers that
//! read the request context, the role hold and the same-origin scope among
//! them, as the hand mount's token path did. The mark is honoured only when it
//! is sealed to the verifier of the gate the plan declares; any other gate and
//! mark pair is refused as unbound.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request};
use axum::middleware::Next;
use axum::response::Response;
use systemprompt_extension::admitted::AdmittedRouteSet;
use systemprompt_extension::reserved::Reservations;
use systemprompt_extension::router::{
    BasePath, BodyLimit, RequestWrap, ResponseContract, RouteCondition, RouteDef, RouteSet,
    SetWraps, StepUp, StepUpWindow, TokenGateDecl, TokenMark, full_path, require_recent_sign_in,
    shadows_reserved_literal,
};
use systemprompt_extension::{RouteProtection, StandingTag};
use tower::ServiceExt;

use super::{check_route_body_limit, protection_of};
use crate::services::middleware::mount::{
    MountError, MountLayers, protect, protect_layered, reserved_guard,
};
use crate::services::middleware::rate_limit::LayerReach;

/// The protection the enumerating mount applies to one declared route of a
/// set.
///
/// It holds the outer protection (the route's spec with the set's layers),
/// the token gate with its inner user protection (with the set's
/// request-context layers), the response contract, the
/// mount conditions, the body limit and the step-up the route declares. The
/// mount applies the plan alone, and refuses a set whose bound wraps disagree
/// with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutePlan {
    pub outer: RouteProtection,
    pub token_gate: Option<TokenGateDecl>,
    pub inner: Option<RouteProtection>,
    pub contract: Option<ResponseContract>,
    pub conditions: Vec<RouteCondition>,
    pub body: BodyLimit,
    pub step_up: Option<StepUp>,
}

impl RoutePlan {
    #[must_use]
    pub fn shares_protection(&self, other: &Self) -> bool {
        self.outer == other.outer
            && self.token_gate == other.token_gate
            && self.inner == other.inner
            && self.contract == other.contract
            && self.conditions == other.conditions
            && (self.body == other.body
                || (bound_per_route(self.body) && bound_per_route(other.body)))
    }
}

const fn bound_per_route(body: BodyLimit) -> bool {
    matches!(body, BodyLimit::Default | BodyLimit::Named(_))
}

#[must_use]
pub fn route_plan(set: &RouteSet, def: &RouteDef) -> RoutePlan {
    let token_gate = set.token_gate();
    let gated = token_gate.is_some();
    let outer = set
        .layers()
        .iter()
        .copied()
        .filter(|layer| !gated || !layer.reads_request_context())
        .fold(protection_of(&def.spec), RouteProtection::with_layer);
    RoutePlan {
        outer,
        token_gate,
        inner: token_gate.map(|gate| {
            set.layers()
                .iter()
                .copied()
                .filter(|layer| layer.reads_request_context())
                .fold(
                    RouteProtection::new(TokenGateDecl::policy(), gate.context),
                    RouteProtection::with_layer,
                )
        }),
        contract: set.contract(),
        conditions: set.conditions().to_vec(),
        body: def.spec.limits.body,
        step_up: set.step_up(def),
    }
}

struct PlannedGroup {
    plan: RoutePlan,
    guarded: bool,
    path: String,
    router: Router,
}

pub(super) fn mount_set(
    set: &AdmittedRouteSet,
    routers: Vec<Router>,
    wraps: &SetWraps,
    layers: &MountLayers,
    (reservations, base): (Reservations, BasePath),
) -> Result<Router, MountError> {
    let mut planned: Vec<PlannedGroup> = Vec::new();
    for (def, router) in set.set.defs().iter().zip(routers) {
        check_route_body_limit(set.set.base(), def, layers)?;
        let plan = route_plan(&set.set, def);
        let path = full_path(set.set.base(), def.path.as_str());
        let router = bound_body(
            stepped_up(router, plan.step_up, layers),
            plan.body,
            wraps,
            &path,
        )?;
        let guarded = set.standing == StandingTag::Install
            && shadows_reserved_literal(reservations, set.set.base(), def);
        match planned
            .iter_mut()
            .find(|group| group.plan.shares_protection(&plan) && group.guarded == guarded)
        {
            Some(group) => group.router = std::mem::take(&mut group.router).merge(router),
            None => planned.push(PlannedGroup {
                plan,
                guarded,
                path,
                router,
            }),
        }
    }
    let mut mounted = Router::new();
    for group in planned {
        let protected = mount_plan(
            group.router,
            &group.plan,
            wraps,
            layers,
            (base, &group.path),
        )?;
        mounted = mounted.merge(if group.guarded {
            reserved_guard::guarded(protected, LayerReach::Routes, reservations)
        } else {
            protected
        });
    }
    Ok(mounted)
}

fn stepped_up(router: Router, step_up: Option<StepUp>, layers: &MountLayers) -> Router {
    match step_up {
        Some(StepUp::RecentSignIn(StepUpWindow::UiSession)) => router.route_layer(
            axum::middleware::from_fn_with_state(layers.ui_session, require_recent_sign_in),
        ),
        None => router,
    }
}

pub(super) fn bound_body(
    router: Router,
    body: BodyLimit,
    wraps: &SetWraps,
    path: &str,
) -> Result<Router, MountError> {
    match body {
        BodyLimit::Named(limit) => {
            let bytes = wraps
                .named(limit)
                .ok_or_else(|| MountError::NamedBodyLimitUnresolved {
                    limit,
                    path: path.to_owned(),
                })?;
            Ok(router.layer(DefaultBodyLimit::max(bytes)))
        },
        BodyLimit::Default | BodyLimit::Agent | BodyLimit::Bytes(_) => Ok(router),
    }
}

fn mount_plan(
    router: Router,
    plan: &RoutePlan,
    wraps: &SetWraps,
    layers: &MountLayers,
    (base, path): (BasePath, &str),
) -> Result<Router, MountError> {
    let router = match (plan.inner.as_ref(), wraps.token_gate.as_ref()) {
        (Some(inner), Some(gate))
            if plan.token_gate.is_some_and(|decl| {
                wraps
                    .token_mark
                    .is_none_or(|mark| mark.verifier() == decl.verifier)
            }) =>
        {
            let user = protect(router.clone(), inner, layers, base.path())?;
            layered(passing_marked(user, router, wraps.token_mark), gate)
        },
        (None, None) if plan.token_gate.is_none() && wraps.token_mark.is_none() => router,
        _ => {
            return Err(MountError::TokenGateUnbound {
                path: path.to_owned(),
            });
        },
    };
    let protected = if matches!(plan.body, BodyLimit::Bytes(_)) {
        protect_layered(router, &plan.outer, layers, base.path())?
    } else {
        protect(router, &plan.outer, layers, base.path())?
    };
    match (plan.contract, wraps.contract.as_ref()) {
        (Some(_), Some(normalise)) => Ok(layered(protected, normalise)),
        (None, None) => Ok(protected),
        (Some(_), None) | (None, Some(_)) => Err(MountError::ContractUnbound {
            path: path.to_owned(),
        }),
    }
}

fn passing_marked(user: Router, routes: Router, mark: Option<TokenMark>) -> Router {
    let Some(mark) = mark else {
        return user;
    };
    user.layer(axum::middleware::from_fn(
        move |request: Request, next: Next| {
            let routes = routes.clone();
            async move {
                if mark.marks(request.extensions()) {
                    routed(routes, request).await
                } else {
                    next.run(request).await
                }
            }
        },
    ))
}

async fn routed(routes: Router, request: Request) -> Response {
    match routes.oneshot(request).await {
        Ok(response) => response,
        Err(never) => match never {},
    }
}

fn layered(router: Router, wrap: &RequestWrap) -> Router {
    let wrap = Arc::clone(wrap);
    router.layer(axum::middleware::from_fn(
        move |request: Request, next: Next| wrap(request, next),
    ))
}
