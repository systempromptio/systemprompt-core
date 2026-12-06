//! The contract words the remaining kernel routers convert onto: the admin,
//! gateway traffic, bridge credential and bridge release shared rate scopes,
//! the subject rate, the gateway role gate, the live-page body limit, the
//! gateway-operations condition and the handler-verified gateway declaration.
//! Each is refused to an install; a shared scope is held only as its anchor
//! names, an admin scope by a core member whose base lies below
//! `/api/v1/admin` and a gateway scope by a holder of a built-in gateway
//! prefix declaring at the own-prefixes claim.

use systemprompt::{CompositionError, reference};
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, GatewayPath, GatewayRouteDecl, NamedBodyLimit, RouteCondition,
    RouteLimits, RouteSet, RouteSpec, ScopeAnchor, SubjectRate, foreign_rate_scope,
    shared_scope_anchor,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, ProtectionLayer, RateBudget, RateLimit, RouteGroup,
    SharedRateScope,
};

use crate::probe::{EXT_BASE, PLAIN, Probe, ProbeState, build_with, ok, profile};

const fn spec(rate: RateLimit, body: BodyLimit) -> RouteSpec {
    RouteSpec::new(
        AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential),
        ContextKind::HandlerResolved,
        RouteLimits { rate, body },
    )
}

const ADMIN: RouteSpec = RouteSpec::new(
    AuthzPolicy::admin(),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::Admin),
        body: BodyLimit::Default,
    },
);

fn install(set: fn() -> RouteSet) -> Result<(), CompositionError> {
    build_with(Probe::new("probe-install", move |c| {
        c.routes(set());
    }))
    .map(|_| ())
}

fn refused_to_install(set: fn() -> RouteSet) {
    let error = install(set).expect_err("the word is a core member's");
    assert!(
        matches!(
            &error,
            CompositionError::SelectionByInstall { owner, base }
                if owner.as_str() == "probe-install" && *base == EXT_BASE
        ),
        "{error:?}"
    );
}

#[test]
fn the_new_shared_scopes_keep_the_hand_mounted_budgets() {
    for (scope, text, budget, label) in [
        (
            SharedRateScope::GatewayTraffic,
            "gateway",
            RateBudget::Gateway,
            "shared:gateway",
        ),
        (
            SharedRateScope::BridgeAuth,
            "bridge_auth",
            RateBudget::BridgeAuth,
            "shared:bridge_auth",
        ),
        (
            SharedRateScope::BridgeRelease,
            "bridge_release",
            RateBudget::PerSecond(5),
            "shared:bridge_release",
        ),
        (
            SharedRateScope::Admin,
            "admin",
            RateBudget::PerSecond(10),
            "shared:admin",
        ),
    ] {
        assert_eq!(scope.scope(), text);
        assert_eq!(scope.budget(), budget);
        assert_eq!(scope.label(), label);
    }
    assert_eq!(
        shared_scope_anchor(SharedRateScope::Admin),
        ScopeAnchor::Within("/api/v1/admin")
    );
    assert_eq!(
        shared_scope_anchor(SharedRateScope::BridgeRelease),
        ScopeAnchor::GatewayPrefixes
    );
}

#[test]
fn the_admin_scope_is_held_only_below_the_admin_namespace_at_a_held_base() {
    let admitted = reference()
        .build(&profile(&[]))
        .expect("the reference composition admits");
    let table = admitted.reservations();
    let at = |base: ApiBase| {
        RouteSet::at::<ProbeState>(BasePath::Api(base), RouteGroup::ContentAndMisc)
            .route(http::Method::GET, "/x", ok, ADMIN)
            .build()
    };
    let keys = at(ApiBase::AdminApiKeys);
    assert_eq!(
        foreign_rate_scope(table, keys.base(), keys.defs(), "identity-http"),
        None
    );
    assert_eq!(
        foreign_rate_scope(table, keys.base(), keys.defs(), "analytics-http"),
        Some(SharedRateScope::Admin),
        "a member that does not hold the base does not hold the scope there"
    );
    let oauth = at(ApiBase::Oauth);
    assert_eq!(
        foreign_rate_scope(table, oauth.base(), oauth.defs(), "identity-http"),
        Some(SharedRateScope::Admin),
        "a held base outside the admin namespace does not hold the scope"
    );
}

#[test]
fn a_gateway_scope_is_held_only_at_the_own_prefixes_claim_by_a_prefix_holder() {
    let admitted = reference()
        .build(&profile(&[]))
        .expect("the reference composition admits");
    let table = admitted.reservations();
    let traffic = spec(
        RateLimit::shared(SharedRateScope::GatewayTraffic).with_bearer_window(),
        BodyLimit::Default,
    );
    let own = RouteSet::gateway::<ProbeState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway)
        .route(http::Method::POST, "/messages", ok, traffic)
        .build();
    for holder in ["gateway-http", "identity-http", "files-http"] {
        assert_eq!(
            foreign_rate_scope(table, own.base(), own.defs(), holder),
            None,
            "{holder}"
        );
    }
    assert_eq!(
        foreign_rate_scope(table, own.base(), own.defs(), "analytics-http"),
        Some(SharedRateScope::GatewayTraffic)
    );
    let claimed =
        RouteSet::gateway::<ProbeState>(GatewayPath::BridgeNotifications, RouteGroup::Gateway)
            .route(
                http::Method::POST,
                "/bridge/notifications/read",
                ok,
                traffic,
            )
            .build();
    assert_eq!(
        foreign_rate_scope(table, claimed.base(), claimed.defs(), "gateway-http"),
        Some(SharedRateScope::GatewayTraffic),
        "a gateway scope is held only at the own-prefixes claim"
    );
    let documents = RouteSet::gateway::<ProbeState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway)
        .route(
            http::Method::POST,
            "/bridge/drive/commit",
            ok,
            spec(
                RateLimit::shared(SharedRateScope::Documents),
                BodyLimit::Default,
            ),
        )
        .build();
    assert_eq!(
        foreign_rate_scope(table, documents.base(), documents.defs(), "files-http"),
        Some(SharedRateScope::Documents),
        "a path-anchored scope is not held from a gateway claim"
    );
}

#[test]
fn an_install_set_selecting_a_subject_rate_is_refused() {
    refused_to_install(|| {
        RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
            .subject_rate(SubjectRate::Content)
            .route(http::Method::GET, "/x", ok, PLAIN)
            .build()
    });
    let set = RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
        .subject_rate(SubjectRate::Content)
        .build();
    assert_eq!(set.subject_rate(), Some(SubjectRate::Content));
    assert!(set.selects_anything() && set.selects_core_only());
    assert_eq!(SubjectRate::Content.budget(), RateBudget::Content);
    assert_eq!(
        SubjectRate::Content.label(),
        "subject_throttle(content_per_second)"
    );
}

#[test]
fn an_install_set_selecting_the_gateway_role_gate_is_refused() {
    refused_to_install(|| {
        RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
            .layer(ProtectionLayer::GatewayRoleGate)
            .route(http::Method::GET, "/x", ok, PLAIN)
            .build()
    });
}

#[test]
fn an_install_route_naming_the_live_page_body_limit_is_refused() {
    refused_to_install(|| {
        RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
            .named_limit(NamedBodyLimit::LivePage, |_| 4 * 1024 * 1024)
            .route(
                http::Method::POST,
                "/x",
                ok,
                RouteSpec::new(
                    AuthzPolicy::user(),
                    ContextKind::User,
                    RouteLimits {
                        rate: PLAIN.limits.rate,
                        body: BodyLimit::Named(NamedBodyLimit::LivePage),
                    },
                ),
            )
            .build()
    });
    assert_eq!(
        NamedBodyLimit::LivePage.label(),
        "live_pages::MAX_BODY_BYTES(4MiB)"
    );
}

#[test]
fn the_gateway_operations_condition_only_withholds_and_is_open_to_an_install() {
    install(|| {
        RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
            .when(RouteCondition::GatewayOperations)
            .route(http::Method::GET, "/x", ok, PLAIN)
            .build()
    })
    .expect("a condition that only withholds the set is not a privilege");
    assert_eq!(
        RouteCondition::GatewayOperations.label(),
        "gateway-operations"
    );
}

#[test]
fn a_handler_verified_gateway_declaration_outside_the_own_prefixes_claim_is_refused() {
    let declare = |handler: bool| {
        build_with(Probe::new("probe-install", move |c| {
            let decl = GatewayRouteDecl::new(
                RouteSet::gateway::<ProbeState>(
                    GatewayPath::BridgeNotifications,
                    RouteGroup::Extensions,
                )
                .route(http::Method::POST, "/bridge/notifications/read", ok, PLAIN)
                .build(),
            );
            c.gateway_route(if handler {
                decl.verified_by_handler()
            } else {
                decl
            });
        }))
        .map(|_| ())
    };
    let error = declare(true).expect_err("admission refuses the declaration");
    assert!(
        matches!(
            &error,
            CompositionError::GatewayRouteSelection { owner } if owner.as_str() == "probe-install"
        ),
        "{error:?}"
    );
    let control = declare(false).expect_err("an install holds no gateway conferral");
    assert!(
        !matches!(&control, CompositionError::GatewayRouteSelection { .. }),
        "negative control: the same declaration verified by the kernel is refused for its \
         missing conferral, not as a selection: {control:?}"
    );
}
