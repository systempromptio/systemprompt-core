//! The enumerating mount over an admission handoff.
//!
//! [`mount_admitted`] re-checks the whole handoff first ([`recheck`]), then
//! mounts every admitted route set its role serves: the set's state is
//! resolved through the kernel with exactly the handles its base was
//! conferred, the routes of a set whose plans are equal are protected once,
//! together, so they share one rate-limit bucket per client as a single
//! declaration does, and the routes of every set at one base are placed there
//! together, after the server's `decorate` hook has layered, set by set, the
//! request extensions composition routes read (the governance watch, the
//! services refresh). A set whose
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
//! body limit innermost, then the token gate's inner user protection (with
//! the set's request-context layers) and the member's gate, then the route's
//! own spec with the set's other protection layers (all of them, the
//! request-context layers inside its context middleware, for a set with no
//! gate), then the response contract outermost. The gate and the contract are
//! request middleware the mount layers itself; neither receives the router. A
//! route's step-up sits innermost on that route, inside the named body limit. A
//! set whose mount condition is unmet is not mounted and logged at `info`; a
//! provided-value condition is met while the conferral row the reservation
//! table binds it to carries a provided value. A set that selects a subject
//! rate gets one per-subject limiter, built from the profile rate the word
//! names, as a request extension on each of its routes, innermost.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Router;
use systemprompt_extension::admitted::AdmittedRouteSet;
use systemprompt_extension::reserved::Reservations;
use systemprompt_extension::router::{
    BasePath, BaseRef, BodyLimit, BuildFeature, DynGatewayOperations, DynProxyBackendResolver,
    DynSubjectCharge, GatewayVerification, RouteCondition, RouteDef, RouteSet, RouteSpec,
    SubjectChargeHandle, SubjectRate, full_path,
};
use systemprompt_extension::{Admitted, RouteGroup, RouteProtection, StandingTag};
use systemprompt_runtime::Kernel;
use systemprompt_traits::FilesConfigView;

#[cfg(feature = "bridge")]
mod bridge_build {
    pub(super) const LINKED: bool = true;
}
#[cfg(not(feature = "bridge"))]
mod bridge_build {
    pub(super) const LINKED: bool = false;
}
#[cfg(feature = "otel")]
mod otel_build {
    pub(super) const LINKED: bool = true;
}
#[cfg(not(feature = "otel"))]
mod otel_build {
    pub(super) const LINKED: bool = false;
}
mod marked;
mod plan;

pub use self::plan::{RoutePlan, route_plan};
use self::plan::{bound_body, mount_set};
use super::recheck::{path_base, recheck};
use super::{MountError, MountLayers, place};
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
    decorate: &dyn Fn(&AdmittedRouteSet, Router) -> Router,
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
        if let Some(condition) = unmet_condition(&set.set, kernel, admitted.reservations()) {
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
        let routers = with_subject_charge(
            set.set.materialize(&resolved)?,
            set.set.subject_rate(),
            layers,
        );
        let wraps = set.set.materialize_wraps(&resolved)?;
        let group = decorate(
            set,
            mount_set(
                set,
                routers,
                &wraps,
                layers,
                (admitted.reservations(), base),
            )?,
        );
        match by_base.iter_mut().find(|(at, _)| *at == base) {
            Some((_, existing)) => *existing = std::mem::take(existing).merge(group),
            None => by_base.push((base, group)),
        }
    }
    for (base, router) in by_base {
        tree = place(tree, base.path(), router);
    }
    Ok(tree)
}

fn with_subject_charge(
    routers: Vec<Router>,
    rate: Option<SubjectRate>,
    layers: &MountLayers,
) -> Vec<Router> {
    let Some(rate) = rate else {
        return routers;
    };
    let charge = layers
        .limits
        .subject_throttle(rate.budget().per_second(layers.limits.config()))
        .map(|throttle| -> DynSubjectCharge { throttle });
    let handle = SubjectChargeHandle::new(charge);
    routers
        .into_iter()
        .map(|router| router.layer(axum::Extension(handle.clone())))
        .collect()
}

fn unmet_condition(
    set: &RouteSet,
    kernel: &Kernel,
    reservations: Reservations,
) -> Option<RouteCondition> {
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
            RouteCondition::Feature(BuildFeature::Bridge) => !bridge_build::LINKED,
            RouteCondition::Feature(BuildFeature::Otel) => !otel_build::LINKED,
            RouteCondition::Provided(value) => !reservations
                .provided_row(*value)
                .is_some_and(|row| kernel.state().confers_row(row.row)),
            RouteCondition::GatewayOperations => {
                kernel.state().find::<DynGatewayOperations>().is_none()
            },
            RouteCondition::TokenRevocations => kernel
                .state()
                .find::<systemprompt_models::auth::DynTokenRevocations>()
                .is_none(),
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

/// One admitted gateway route, materialised, and who verifies its gateway
/// credential: the gateway's verifier, or its own handler.
#[derive(Debug)]
pub struct MountedGatewayRoute {
    pub router: Router,
    pub protection: RouteProtection,
    pub verification: GatewayVerification,
}

pub fn gateway_routes(
    admitted: &Admitted,
    kernel: &Kernel,
) -> Result<Vec<MountedGatewayRoute>, MountError> {
    recheck(admitted)?;
    let mut mounted = Vec::new();
    for route in admitted.gateway_routes() {
        let set = &route.decl.router;
        if let Some(condition) = unmet_condition(set, kernel, admitted.reservations()) {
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
                verification: route.decl.verification(),
            });
        }
    }
    Ok(mounted)
}
