//! The enumerating mount over an admission handoff.
//!
//! [`mount_admitted`] re-checks the whole handoff first ([`recheck`]), then
//! mounts every admitted route set its role serves: the set's state is
//! resolved through the kernel with exactly the handles its base was
//! conferred, each declared route is protected with its own spec, and the
//! routes of every set at one base are placed there together, after the
//! server's `decorate` hook has layered the request extensions every
//! composition route reads (the governance watch, the services refresh). A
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
//! then the response contract outermost. A set whose mount condition is unmet
//! is not mounted and logged at `info`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use systemprompt_extension::router::{
    BasePath, BaseRef, BodyLimit, DynProxyBackendResolver, RouteCondition, RouteDef, RouteSet,
    RouteSpec, SetWraps, full_path, shadows_reserved_literal,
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
    decorate: &dyn Fn(Router) -> Router,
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
        let mut group = Router::new();
        for (def, router) in set.set.defs().iter().zip(routers) {
            check_route_body_limit(set.set.base(), def, layers)?;
            let protected = mount_route(router, &set.set, def, &wraps, layers, base)?;
            group = group.merge(
                if set.standing == StandingTag::Install
                    && shadows_reserved_literal(admitted.reservations(), set.set.base(), def)
                {
                    reserved_guard::guarded(protected, LayerReach::Routes, admitted.reservations())
                } else {
                    protected
                },
            );
        }
        match by_base.iter_mut().find(|(at, _)| *at == base) {
            Some((_, existing)) => *existing = std::mem::take(existing).merge(group),
            None => by_base.push((base, group)),
        }
    }
    for (base, router) in by_base {
        tree = place(tree, base.path(), decorate(router));
    }
    Ok(tree)
}

/// The protection the enumerating mount applies to one declared route of a
/// set: the outer protection (the route's spec with the set's layers), the
/// token gate's inner user protection, the mount conditions and the body limit
/// the route declares.
#[derive(Debug, Clone)]
pub struct RoutePlan {
    pub outer: RouteProtection,
    pub inner: Option<RouteProtection>,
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
    RoutePlan {
        outer,
        inner: set
            .token_gate()
            .map(|gate| RouteProtection::new(gate.policy(), gate.context)),
        conditions: set.conditions().to_vec(),
        body: def.spec.limits.body,
    }
}

fn mount_route(
    router: Router,
    set: &RouteSet,
    def: &RouteDef,
    wraps: &SetWraps,
    layers: &MountLayers,
    base: BasePath,
) -> Result<Router, MountError> {
    let plan = route_plan(set, def);
    let path = || full_path(set.base(), def.path.as_str());
    let router = match plan.body {
        BodyLimit::Named(limit) => {
            let bytes = wraps
                .named(limit)
                .ok_or_else(|| MountError::NamedBodyLimitUnresolved {
                    limit,
                    path: path(),
                })?;
            router.layer(DefaultBodyLimit::max(bytes))
        },
        BodyLimit::Default | BodyLimit::Agent | BodyLimit::Bytes(_) => router,
    };
    let router = match (plan.inner.as_ref(), wraps.token_gate.as_ref()) {
        (Some(inner), Some(gate)) => gate(protect(router, inner, layers, base.path())?),
        (None, None) => router,
        (Some(_), None) | (None, Some(_)) => {
            return Err(MountError::TokenGateUnbound { path: path() });
        },
    };
    let protected = if matches!(plan.body, BodyLimit::Bytes(_)) {
        protect_layered(router, &plan.outer, layers, base.path())?
    } else {
        protect(router, &plan.outer, layers, base.path())?
    };
    let Some(normalise) = wraps.contract.as_ref() else {
        return Ok(protected);
    };
    Ok(normalise(protected))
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
            RouteCondition::Feature(_) => false,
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
            let router = match def.spec.limits.body {
                BodyLimit::Named(limit) => {
                    let bytes =
                        wraps
                            .named(limit)
                            .ok_or_else(|| MountError::NamedBodyLimitUnresolved {
                                limit,
                                path: full_path(set.base(), def.path.as_str()),
                            })?;
                    router.layer(DefaultBodyLimit::max(bytes))
                },
                BodyLimit::Default | BodyLimit::Agent | BodyLimit::Bytes(_) => router,
            };
            mounted.push(MountedGatewayRoute {
                router,
                protection: protection_of(&def.spec),
            });
        }
    }
    Ok(mounted)
}
