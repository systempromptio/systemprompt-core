//! The enumerating mount over an admission handoff.
//!
//! [`mount_admitted`] re-checks the whole handoff first ([`recheck`]), then
//! mounts every admitted route set its role serves: the set's state is
//! resolved through the kernel with exactly the handles its base was
//! conferred, the routes of a set whose plans are equal are protected once,
//! together, so they share one rate-limit bucket per client as a single
//! declaration does, and the routes of every set at one base are placed there
//! together, after the
//! server's `decorate` hook has layered, base by base, the request extensions
//! composition routes read (the governance watch, the services refresh). A
//! set whose
//! state needs a handle its base was not conferred fails with
//! [`MountError::Resolve`]. A route's own byte limit (`BodyLimit::Bytes`) of
//! zero or above `MountLayers::body_ceiling` (the profile's
//! `server.max_route_body_bytes`) refuses the mount with
//! [`MountError::RouteBodyLimit`], naming the route; within it, an install
//! route mounts with that limit, while a core route above the server default
//! must still be a listed body-limit exemption. An install route
//! admitted beside a reserved literal is wrapped so it answers `404` for any
//! request that falls under a reserved entry.
//!
//! What a set selects is applied in a fixed order ([`route_plan`]): a named
//! body limit innermost, then the token gate's inner user protection and the
//! member's gate, then the route's own spec with the set's protection layers,
//! then the response contract outermost. The gate and the contract are request
//! middleware the mount layers itself; neither receives the router. A set whose mount condition is unmet
//! is not mounted and logged at `info`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request};
use axum::middleware::Next;
use systemprompt_extension::admitted::AdmittedRouteSet;
use systemprompt_extension::reserved::Reservations;
use systemprompt_extension::router::{
    BasePath, BaseRef, BodyLimit, BuildFeature, DynProxyBackendResolver, RequestWrap,
    ResponseContract, RouteCondition, RouteDef, RouteSet, RouteSpec, SetWraps, TokenGateDecl,
    full_path, shadows_reserved_literal,
};
use systemprompt_extension::{Admitted, RouteGroup, RouteProtection, StandingTag};
use systemprompt_runtime::Kernel;
use systemprompt_traits::FilesConfigView;

use super::recheck::{path_base, recheck};
use super::{MountError, MountLayers, place, protect, protect_layered, reserved_guard};
use crate::services::middleware::rate_limit::LayerReach;
use crate::services::server::routes::Composed;

pub const fn protection_of(spec: &RouteSpec) -> RouteProtection {
    let protection = RouteProtection::new(spec.policy, spec.context);
    let protection = if spec.limits.rate.is_unthrottled() {
        protection
    } else {
        protection.with_rate_limit(spec.limits.rate)
    };
    match spec.limits.body {
        BodyLimit::Default | BodyLimit::Named(_) => protection,
        BodyLimit::Agent => {
            protection.with_body_limit(systemprompt_models::net::AGENT_REQUEST_BODY_LIMIT_BYTES)
        },
        BodyLimit::Bytes(bytes) => protection.with_body_limit(bytes),
    }
}

pub fn mount_admitted(
    mut tree: Router,
    composed: Composed<'_>,
    layers: &MountLayers,
    serves: &dyn Fn(RouteGroup) -> bool,
    decorate: &dyn Fn(BasePath, Router) -> Router,
) -> Result<Router, MountError> {
    let Composed { admitted, kernel } = composed;
    recheck(admitted)?;
    let mut by_base: Vec<(BasePath, Router)> = Vec::new();
    for set in admitted.routes() {
        let base = path_base(&set.set)?;
        if !serves(set.set.group()) {
            tracing::info!(
                owner = %set.owner,
                base_path = base.path(),
                group = ?set.set.group(),
                reason = "role_does_not_serve_group",
                "Route set not mounted"
            );
            continue;
        }
        if let Some(condition) = unmet_condition(&set.set, kernel) {
            tracing::info!(
                owner = %set.owner,
                base_path = base.path(),
                condition = condition.label(),
                reason = "mount_condition_unmet",
                "Route set not mounted"
            );
            continue;
        }
        let resolved = kernel.route_scoped(&set.owner, set.standing, &set.handles);
        let routers = set.set.materialize(&resolved)?;
        let wraps = set.set.materialize_wraps(&resolved)?;
        let group = mount_set(set, routers, &wraps, layers, admitted.reservations(), base)?;
        match by_base.iter_mut().find(|(at, _)| *at == base) {
            Some((_, existing)) => *existing = std::mem::take(existing).merge(group),
            None => by_base.push((base, group)),
        }
    }
    for (base, router) in by_base {
        tree = place(tree, base.path(), decorate(base, router));
    }
    Ok(tree)
}

/// The protection the enumerating mount applies to one declared route of a
/// set: the outer protection (the route's spec with the set's layers), the
/// token gate with its inner user protection, the response contract, the mount
/// conditions and the body limit the route declares. The mount applies the
/// plan alone, and refuses a set whose bound wraps disagree with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutePlan {
    pub outer: RouteProtection,
    pub token_gate: Option<TokenGateDecl>,
    pub inner: Option<RouteProtection>,
    pub contract: Option<ResponseContract>,
    pub conditions: Vec<RouteCondition>,
    pub body: BodyLimit,
}

#[must_use]
pub fn route_plan(set: &RouteSet, def: &RouteDef) -> RoutePlan {
    let outer = set
        .layers()
        .iter()
        .fold(protection_of(&def.spec), |protection, layer| {
            protection.with_layer(*layer)
        });
    let token_gate = set.token_gate();
    RoutePlan {
        outer,
        token_gate,
        inner: token_gate.map(|gate| RouteProtection::new(gate.policy(), gate.context)),
        contract: set.contract(),
        conditions: set.conditions().to_vec(),
        body: def.spec.limits.body,
    }
}

struct PlannedGroup {
    plan: RoutePlan,
    guarded: bool,
    path: String,
    router: Router,
}

fn mount_set(
    set: &AdmittedRouteSet,
    routers: Vec<Router>,
    wraps: &SetWraps,
    layers: &MountLayers,
    reservations: Reservations,
    base: BasePath,
) -> Result<Router, MountError> {
    let mut planned: Vec<PlannedGroup> = Vec::new();
    for (def, router) in set.set.defs().iter().zip(routers) {
        check_route_body_limit(set.set.base(), def, layers)?;
        let plan = route_plan(&set.set, def);
        let path = full_path(set.set.base(), def.path.as_str());
        let router = bound_body(router, plan.body, wraps, &path)?;
        let guarded = set.standing == StandingTag::Install
            && shadows_reserved_literal(reservations, set.set.base(), def);
        match planned
            .iter_mut()
            .find(|group| group.plan == plan && group.guarded == guarded)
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
        let protected = mount_plan(group.router, &group.plan, wraps, layers, base, &group.path)?;
        mounted = mounted.merge(if group.guarded {
            reserved_guard::guarded(protected, LayerReach::Routes, reservations)
        } else {
            protected
        });
    }
    Ok(mounted)
}

fn bound_body(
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
    base: BasePath,
    path: &str,
) -> Result<Router, MountError> {
    let router = match (plan.inner.as_ref(), wraps.token_gate.as_ref()) {
        (Some(inner), Some(gate)) if plan.token_gate.is_some() => {
            layered(protect(router, inner, layers, base.path())?, gate)
        },
        (None, None) if plan.token_gate.is_none() => router,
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

fn layered(router: Router, wrap: &RequestWrap) -> Router {
    let wrap = Arc::clone(wrap);
    router.layer(axum::middleware::from_fn(
        move |request: Request, next: Next| wrap(request, next),
    ))
}

fn unmet_condition(set: &RouteSet, kernel: &Kernel) -> Option<RouteCondition> {
    set.conditions()
        .iter()
        .copied()
        .find(|condition| match condition {
            RouteCondition::DocumentsEnabled => !kernel
                .state()
                .find::<Arc<FilesConfigView>>()
                .is_some_and(|view| view.documents_enabled),
            RouteCondition::McpProxyBackends => {
                kernel.state().find::<DynProxyBackendResolver>().is_none()
            },
            RouteCondition::Feature(BuildFeature::Bridge) => !cfg!(feature = "bridge"),
            RouteCondition::Feature(BuildFeature::Otel) => !cfg!(feature = "otel"),
        })
}

fn check_route_body_limit(
    base: BaseRef,
    def: &RouteDef,
    layers: &MountLayers,
) -> Result<(), MountError> {
    match def.spec.limits.body {
        BodyLimit::Bytes(declared) if declared == 0 || declared > layers.body_ceiling => {
            Err(MountError::RouteBodyLimit {
                method: def.method.clone(),
                path: full_path(base, def.path.as_str()),
                declared,
                ceiling: layers.body_ceiling,
            })
        },
        BodyLimit::Default | BodyLimit::Agent | BodyLimit::Bytes(_) | BodyLimit::Named(_) => Ok(()),
    }
}

/// One admitted gateway route, materialised and ready to be placed under the
/// gateway's verifier.
#[derive(Debug)]
pub struct MountedGatewayRoute {
    pub router: Router,
    pub protection: RouteProtection,
}

pub fn gateway_routes(
    admitted: &Admitted,
    kernel: &Kernel,
) -> Result<Vec<MountedGatewayRoute>, MountError> {
    recheck(admitted)?;
    let mut mounted = Vec::new();
    for route in admitted.gateway_routes() {
        let set = &route.decl.router;
        if let Some(condition) = unmet_condition(set, kernel) {
            tracing::info!(
                owner = %route.owner,
                condition = condition.label(),
                reason = "mount_condition_unmet",
                "Gateway route not mounted"
            );
            continue;
        }
        let resolved = kernel.route_scoped(
            &route.owner,
            admitted
                .built()
                .standing_of(&route.owner)
                .unwrap_or(StandingTag::Install),
            &[],
        );
        let routers = set.materialize(&resolved)?;
        let wraps = set.materialize_wraps(&resolved)?;
        for (def, router) in set.defs().iter().zip(routers) {
            let path = full_path(set.base(), def.path.as_str());
            let router = bound_body(router, def.spec.limits.body, &wraps, &path)?;
            mounted.push(MountedGatewayRoute {
                router,
                protection: protection_of(&def.spec),
            });
        }
    }
    Ok(mounted)
}
