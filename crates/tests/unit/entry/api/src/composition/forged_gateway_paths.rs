//! A gateway route's every def is confined to the gateway path it claims: a
//! def outside the claim or under a built-in gateway prefix is refused by the
//! kernel's re-check of a forged handoff, and gateway defs join the
//! route-conflict check. A gateway route selecting a protection layer, or an
//! install's declaring the unthrottled rate, is refused; an own-prefixes def
//! under another member's prefix or outside every prefix is refused, one under
//! its own member's prefix is refused when the member holds no core standing,
//! and a handler-verified declaration or a gateway shared rate scope is refused
//! outside a core member's own-prefixes claim, standing deciding between the
//! same holder's two declarations. A handler-verified declaration with any
//! route not verified by its handler is refused, and an install's is refused
//! before its defs are walked.

use systemprompt_api::services::middleware::{MountError, recheck};
use systemprompt_extension::admitted::AdmittedGatewayRoute;
use systemprompt_extension::router::{
    Allowance, BaseRef, BodyLimit, GatewayPath, GatewayRouteDecl, RouteLimits, RouteMethod,
    RouteSet, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, ProtectionLayer, RateLimit, RouteGroup,
    SharedRateScope, StandingTag,
};
use systemprompt_identifiers::ExtensionId;

use super::forge::{PLAIN_LIMITS, ProbeState, entry, forged, forged_standing, gateway_set, ok};

fn bridge_route(paths: &[&'static str]) -> AdmittedGatewayRoute {
    let shape = entry(
        "notifications-http",
        BaseRef::Gateway(GatewayPath::BridgeNotifications),
        Allowance::GatewayRoute,
    );
    let spec = RouteSpec::new(shape.shape.policy, shape.shape.context, shape.shape.limits);
    let routes: Vec<_> = paths
        .iter()
        .map(|path| (http::Method::POST, *path, spec))
        .collect();
    AdmittedGatewayRoute {
        owner: ExtensionId::new("notifications-http"),
        decl: GatewayRouteDecl::new(gateway_set(
            GatewayPath::BridgeNotifications,
            shape.group,
            &routes,
        )),
    }
}

#[test]
fn a_def_outside_the_claimed_gateway_path_is_refused() {
    let outcome = recheck(&forged(vec![], vec![bridge_route(&["/whoami"])]));
    assert!(
        matches!(
            &outcome,
            Err(MountError::GatewayRouteOutsideClaim { path, claimed: "/bridge/notifications" })
                if path == "/whoami"
        ),
        "{outcome:?}"
    );
}

#[test]
fn a_def_under_a_builtin_gateway_prefix_is_refused() {
    for (path, builtin) in [
        ("/models/x", "/models"),
        ("/messages", "/messages"),
        ("/", "/"),
    ] {
        let outcome = recheck(&forged(vec![], vec![bridge_route(&[path])]));
        assert!(
            matches!(
                &outcome,
                Err(MountError::GatewayRouteUnderBuiltin { path: p, builtin: b })
                    if p == path && *b == builtin
            ),
            "{path}: {outcome:?}"
        );
    }
}

#[test]
fn a_def_within_the_claim_passes_the_recheck() {
    recheck(&forged(
        vec![],
        vec![bridge_route(&[
            "/bridge/notifications/read",
            "/bridge/notifications/whoami",
        ])],
    ))
    .expect("negative control: defs inside the claimed gateway path pass");
}

#[test]
fn two_gateway_defs_claiming_one_request_conflict() {
    let outcome = recheck(&forged(
        vec![],
        vec![
            bridge_route(&["/bridge/notifications/read"]),
            bridge_route(&["/bridge/notifications/read"]),
        ],
    ));
    assert!(
        matches!(
            &outcome,
            Err(MountError::RouteConflict { method: RouteMethod::One(m), path })
                if *m == http::Method::POST && path == "/v1/bridge/notifications/read"
        ),
        "{outcome:?}"
    );
    recheck(&forged(
        vec![],
        vec![
            bridge_route(&["/bridge/notifications/read"]),
            bridge_route(&["/bridge/notifications/seen"]),
        ],
    ))
    .expect("negative control: distinct gateway defs do not conflict");
}

fn own_prefix_route(owner: &str, path: &'static str) -> AdmittedGatewayRoute {
    let spec = RouteSpec::new(AuthzPolicy::user(), ContextKind::User, PLAIN_LIMITS);
    AdmittedGatewayRoute {
        owner: ExtensionId::new(owner),
        decl: GatewayRouteDecl::new(gateway_set(
            GatewayPath::OwnPrefixes,
            RouteGroup::Extensions,
            &[(http::Method::POST, path, spec)],
        )),
    }
}

#[test]
fn a_gateway_route_selecting_a_protection_layer_is_refused() {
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
                .layer(ProtectionLayer::RefuseFileManagedClientWrites)
                .route(http::Method::POST, "/bridge/notifications/read", ok, spec)
                .build(),
        ),
    };
    let outcome = recheck(&forged(vec![], vec![route]));
    assert!(
        matches!(
            &outcome,
            Err(MountError::GatewayRouteSelection { owner }) if owner.as_str() == "notifications-http"
        ),
        "{outcome:?}"
    );
}

#[test]
fn an_install_gateway_route_declaring_the_unthrottled_rate_is_refused() {
    let limits = RouteLimits {
        rate: RateLimit::unthrottled(),
        body: BodyLimit::Default,
    };
    let route = AdmittedGatewayRoute {
        owner: ExtensionId::new("probe-install"),
        decl: GatewayRouteDecl::new(gateway_set(
            GatewayPath::BridgeNotifications,
            RouteGroup::Extensions,
            &[(
                http::Method::POST,
                "/bridge/notifications/read",
                RouteSpec::new(AuthzPolicy::user(), ContextKind::User, limits),
            )],
        )),
    };
    let outcome = recheck(&forged(vec![], vec![route]));
    assert!(
        matches!(&outcome, Err(MountError::GatewayRouteSelection { .. })),
        "{outcome:?}"
    );
}

#[test]
fn an_own_prefix_def_under_another_members_prefix_is_refused() {
    let outcome = recheck(&forged(
        vec![],
        vec![own_prefix_route("gateway-http", "/auth/bridge/pat")],
    ));
    assert!(
        matches!(
            &outcome,
            Err(MountError::GatewayRouteUnderBuiltin {
                builtin: "/auth/bridge/pat",
                ..
            })
        ),
        "{outcome:?}"
    );
}

#[test]
fn an_own_prefix_def_outside_every_prefix_is_refused() {
    let outcome = recheck(&forged(
        vec![],
        vec![own_prefix_route("gateway-http", "/probe-outside")],
    ));
    assert!(
        matches!(&outcome, Err(MountError::GatewayRouteOutsideClaim { .. })),
        "{outcome:?}"
    );
}

#[test]
fn an_own_prefix_def_under_its_members_own_prefix_is_refused_without_core_standing() {
    let outcome = recheck(&forged(
        vec![],
        vec![own_prefix_route("gateway-http", "/otel/probe")],
    ));
    assert!(
        matches!(
            &outcome,
            Err(MountError::OwnPrefixesRefused { owner }) if owner.as_str() == "gateway-http"
        ),
        "{outcome:?}"
    );
}

#[test]
fn a_handler_verified_declaration_outside_the_own_prefixes_claim_is_refused() {
    let mut route = bridge_route(&["/bridge/notifications/read"]);
    route.decl = route.decl.verified_by_handler();
    let outcome = recheck(&forged(vec![], vec![route]));
    assert!(
        matches!(
            &outcome,
            Err(MountError::GatewayRouteSelection { owner }) if owner.as_str() == "notifications-http"
        ),
        "{outcome:?}"
    );
}

fn own_core_route(
    owner: &'static str,
    routes: &[(&'static str, RouteSpec)],
    by_handler: bool,
) -> AdmittedGatewayRoute {
    let routes: Vec<_> = routes
        .iter()
        .map(|(path, spec)| (http::Method::POST, *path, *spec))
        .collect();
    let decl = GatewayRouteDecl::new(gateway_set(
        GatewayPath::OwnPrefixes,
        RouteGroup::Gateway,
        &routes,
    ));
    AdmittedGatewayRoute {
        owner: ExtensionId::new(owner),
        decl: if by_handler {
            decl.verified_by_handler()
        } else {
            decl
        },
    }
}

fn is_selection(outcome: &Result<(), MountError>) -> bool {
    matches!(outcome, Err(MountError::GatewayRouteSelection { .. }))
}

const GATEWAY_CREDENTIAL: RouteSpec = RouteSpec::new(
    AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential),
    ContextKind::HandlerResolved,
    PLAIN_LIMITS,
);

#[test]
fn a_gateway_scope_drawn_without_core_standing_is_refused() {
    let traffic = RouteSpec::new(
        AuthzPolicy::user(),
        ContextKind::User,
        RouteLimits {
            rate: RateLimit::shared(SharedRateScope::GatewayTraffic),
            body: BodyLimit::Default,
        },
    );
    let draw = |standing| {
        recheck(&forged_standing(
            "gateway-http",
            standing,
            vec![own_core_route(
                "gateway-http",
                &[("/messages", traffic)],
                false,
            )],
        ))
    };
    let outcome = draw(StandingTag::Install);
    assert!(
        matches!(
            &outcome,
            Err(MountError::GatewayRouteSelection { owner }) if owner.as_str() == "gateway-http"
        ),
        "{outcome:?}"
    );
    let control = draw(StandingTag::Core);
    assert!(
        !is_selection(&control),
        "negative control: the same holder with core standing draws the scope, so standing \
         decides: {control:?}"
    );
}

#[test]
fn a_handler_verified_declaration_with_a_route_not_verified_by_its_handler_is_refused() {
    let public = RouteSpec::new(AuthzPolicy::public(), ContextKind::Public, PLAIN_LIMITS);
    let declare = |routes: &[(&'static str, RouteSpec)]| {
        recheck(&forged_standing(
            "gateway-http",
            StandingTag::Core,
            vec![own_core_route("gateway-http", routes, true)],
        ))
    };
    for (label, routes) in [
        ("public", vec![("/messages", public)]),
        (
            "mixed",
            vec![("/messages", GATEWAY_CREDENTIAL), ("/models", public)],
        ),
    ] {
        let outcome = declare(&routes);
        assert!(
            matches!(
                &outcome,
                Err(MountError::GatewayRouteSelection { owner }) if owner.as_str() == "gateway-http"
            ),
            "{label}: {outcome:?}"
        );
    }
    let control = declare(&[
        ("/messages", GATEWAY_CREDENTIAL),
        ("/models", GATEWAY_CREDENTIAL),
    ]);
    assert!(
        !is_selection(&control),
        "negative control: every route verified by its handler passes the selection check: \
         {control:?}"
    );
}

#[test]
fn an_install_handler_verified_declaration_at_the_own_prefixes_claim_is_refused_before_its_defs() {
    let outcome = recheck(&forged(
        vec![],
        vec![own_core_route(
            "probe-install",
            &[("/probe-outside", GATEWAY_CREDENTIAL)],
            true,
        )],
    ));
    assert!(
        matches!(
            &outcome,
            Err(MountError::GatewayRouteSelection { owner }) if owner.as_str() == "probe-install"
        ),
        "a def outside every prefix would be refused OutsideClaim by the def walk; the selection \
         refusal comes first: {outcome:?}"
    );
}
