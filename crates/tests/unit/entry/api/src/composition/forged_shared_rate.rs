//! The kernel's re-check of a shared rate scope: an install's route drawing
//! on one is refused, a core member's route drawing on a scope whose anchor
//! base another member holds is refused, and a core gateway route drawing on
//! one is refused. A route set's plan carries the shared scope on the route's
//! own protection, so the mount draws on the scope's one throttle.

use systemprompt_api::services::middleware::{MountError, recheck, route_plan};
use systemprompt_extension::admitted::{AdmittedGatewayRoute, AdmittedRouteSet};
use systemprompt_extension::router::{
    Allowance, BaseRef, GatewayPath, GatewayRouteDecl, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{RateLimit, RouteGroup, SharedRateScope, StandingTag};
use systemprompt_identifiers::ExtensionId;

use super::forge::{ANALYTICS, ProbeState, entry, forged, ok, routed, spec_of};

const DOCUMENTS_SCOPE: RateLimit = RateLimit::shared(SharedRateScope::Documents);

const fn drawing_on_documents(spec: RouteSpec) -> RouteSpec {
    RouteSpec::new(
        spec.policy,
        spec.context,
        RouteLimits {
            rate: DOCUMENTS_SCOPE,
            body: spec.limits.body,
        },
    )
}

fn analytics_spec() -> RouteSpec {
    spec_of(entry(
        "analytics-http",
        BaseRef::Path(ANALYTICS),
        Allowance::ReservedPrefix,
    ))
}

fn analytics_drawing_on_documents() -> RouteSet {
    RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
        .route(
            http::Method::GET,
            "/stream",
            ok,
            drawing_on_documents(analytics_spec()),
        )
        .build()
}

#[test]
fn an_install_drawing_on_a_shared_rate_scope_is_refused_by_the_kernel() {
    let install = AdmittedRouteSet {
        owner: ExtensionId::new("probe-install"),
        standing: StandingTag::Install,
        set: analytics_drawing_on_documents(),
        handles: Vec::new(),
    };
    let outcome = recheck(&forged(vec![install], vec![]));
    assert!(
        matches!(&outcome, Err(MountError::SelectionByInstall { .. })),
        "{outcome:?}"
    );
}

#[test]
fn a_core_member_drawing_on_another_members_scope_is_refused() {
    let outcome = recheck(&forged(
        vec![routed(
            "analytics-http",
            analytics_drawing_on_documents(),
            vec![],
        )],
        vec![],
    ));
    assert!(
        matches!(
            &outcome,
            Err(MountError::SharedRateScopeForeign { base, owner, scope })
                if *base == ANALYTICS
                    && owner.as_str() == "analytics-http"
                    && *scope == SharedRateScope::Documents
        ),
        "{outcome:?}"
    );
    let own = RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
        .route(http::Method::GET, "/stream", ok, analytics_spec())
        .build();
    assert!(
        recheck(&forged(vec![routed("analytics-http", own, vec![])], vec![])).is_ok(),
        "negative control: the same route under its own rate limit passes"
    );
}

#[test]
fn a_core_gateway_route_drawing_on_a_shared_rate_scope_is_refused() {
    let shape = entry(
        "notifications-http",
        BaseRef::Gateway(GatewayPath::BridgeNotifications),
        Allowance::GatewayRoute,
    );
    let spec = RouteSpec::new(shape.shape.policy, shape.shape.context, shape.shape.limits);
    let route = AdmittedGatewayRoute {
        owner: ExtensionId::new("notifications-http"),
        decl: GatewayRouteDecl::new(
            RouteSet::gateway::<ProbeState>(GatewayPath::BridgeNotifications, shape.group)
                .route(
                    http::Method::POST,
                    "/bridge/notifications/read",
                    ok,
                    drawing_on_documents(spec),
                )
                .build(),
        ),
    };
    let outcome = recheck(&forged(vec![], vec![route]));
    assert!(
        matches!(
            &outcome,
            Err(MountError::GatewayRouteSelection { owner })
                if owner.as_str() == "notifications-http"
        ),
        "{outcome:?}"
    );
}

#[test]
fn the_plan_carries_the_shared_scope_on_the_routes_own_protection() {
    let set = analytics_drawing_on_documents();
    let plan = route_plan(&set, &set.defs()[0]);
    assert_eq!(plan.outer.rate_limit, Some(DOCUMENTS_SCOPE));
    let own = RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
        .route(http::Method::GET, "/stream", ok, analytics_spec())
        .build();
    assert_ne!(
        route_plan(&own, &own.defs()[0]).outer.rate_limit,
        Some(DOCUMENTS_SCOPE),
        "a route under its own rate limit is planned with its own throttle"
    );
}
