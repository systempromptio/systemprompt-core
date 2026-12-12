//! The contract words the remaining kernel routers convert onto: the admin,
//! gateway traffic, bridge credential and bridge release shared rate scopes,
//! the subject rate, the gateway role gate, the live-page body limit, the
//! gateway-operations condition and the handler-verified gateway declaration.
//! Each is refused to an install; a shared scope is held only as its anchor
//! names: the admin scope only at the API-key, admin CLI and admin services
//! bases by their holder, and each gateway scope only at the own-prefixes
//! claim for a def under one of that scope's own built-in prefixes, by that
//! prefix's holder. A handler-verified gateway declaration stands only when
//! every route's policy is the gateway credential verified by the handler.

use systemprompt::{CompositionError, reference};
use systemprompt_extension::reserved::BUILTIN_GATEWAY_PREFIXES;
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
        ScopeAnchor::Bases(&[
            ApiBase::AdminApiKeys,
            ApiBase::AdminCli,
            ApiBase::AdminServices
        ])
    );
    assert_eq!(
        shared_scope_anchor(SharedRateScope::BridgeRelease),
        ScopeAnchor::GatewayPrefixes(&[
            "/bridge/latest",
            "/bridge/download",
            "/harness/latest",
            "/harness/download",
        ])
    );
}

fn gateway_prefixes(scope: SharedRateScope) -> &'static [&'static str] {
    match shared_scope_anchor(scope) {
        ScopeAnchor::GatewayPrefixes(prefixes) => prefixes,
        other => panic!("{scope:?} is gateway-anchored: {other:?}"),
    }
}

#[test]
fn the_gateway_scopes_partition_the_builtin_gateway_prefixes() {
    let scopes = [
        SharedRateScope::GatewayTraffic,
        SharedRateScope::BridgeAuth,
        SharedRateScope::BridgeRelease,
    ];
    for prefix in BUILTIN_GATEWAY_PREFIXES {
        let holders: Vec<_> = scopes
            .iter()
            .filter(|scope| gateway_prefixes(**scope).contains(prefix))
            .collect();
        assert_eq!(holders.len(), 1, "{prefix}: {holders:?}");
    }
    let listed: usize = scopes
        .iter()
        .map(|scope| gateway_prefixes(*scope).len())
        .sum();
    assert_eq!(listed, BUILTIN_GATEWAY_PREFIXES.len());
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
    for (base, holder) in [
        (ApiBase::AdminBrain, "brain-http"),
        (ApiBase::AdminNotifications, "notifications-http"),
    ] {
        let other = at(base);
        assert_eq!(
            foreign_rate_scope(table, other.base(), other.defs(), holder),
            Some(SharedRateScope::Admin),
            "{holder} holds another admin base, which the admin bucket never covered"
        );
    }
}

#[test]
fn a_gateway_scope_is_held_only_under_its_own_prefixes_by_their_holder() {
    let admitted = reference()
        .build(&profile(&[]))
        .expect("the reference composition admits");
    let table = admitted.reservations();
    let traffic = spec(
        RateLimit::shared(SharedRateScope::GatewayTraffic).with_bearer_window(),
        BodyLimit::Default,
    );
    let own_at = |path: &'static str, rate: RateLimit| {
        RouteSet::gateway::<ProbeState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway)
            .route(http::Method::POST, path, ok, spec(rate, BodyLimit::Default))
            .build()
    };
    let shared = |scope| RateLimit::shared(scope).with_bearer_window();
    for (path, scope, holder) in [
        ("/messages", SharedRateScope::GatewayTraffic, "gateway-http"),
        ("/fetch", SharedRateScope::GatewayTraffic, "gateway-http"),
        (
            "/bridge/drive/commit",
            SharedRateScope::GatewayTraffic,
            "files-http",
        ),
        (
            "/auth/bridge/pat",
            SharedRateScope::BridgeAuth,
            "identity-http",
        ),
        (
            "/bridge/latest",
            SharedRateScope::BridgeRelease,
            "gateway-http",
        ),
    ] {
        let own = own_at(path, shared(scope));
        assert_eq!(
            foreign_rate_scope(table, own.base(), own.defs(), holder),
            None,
            "{holder} at {path}"
        );
    }
    for (path, scope, holder) in [
        (
            "/auth/bridge/pat",
            SharedRateScope::GatewayTraffic,
            "identity-http",
        ),
        (
            "/bridge/drive/commit",
            SharedRateScope::BridgeAuth,
            "files-http",
        ),
        (
            "/bridge/drive/commit",
            SharedRateScope::BridgeRelease,
            "files-http",
        ),
        ("/messages", SharedRateScope::BridgeAuth, "gateway-http"),
        (
            "/messages",
            SharedRateScope::GatewayTraffic,
            "identity-http",
        ),
        (
            "/messages",
            SharedRateScope::GatewayTraffic,
            "analytics-http",
        ),
    ] {
        let own = own_at(path, shared(scope));
        assert_eq!(
            foreign_rate_scope(table, own.base(), own.defs(), holder),
            Some(scope),
            "{holder} drawing {scope:?} at {path}: the hand mount never gave it that bucket"
        );
    }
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
fn a_handler_verified_declaration_names_the_gateway_credential_on_every_route() {
    let verified = spec(PLAIN.limits.rate, BodyLimit::Default);
    let public = RouteSpec::new(AuthzPolicy::public(), ContextKind::Public, PLAIN.limits);
    let declare = |routes: &[(&'static str, RouteSpec)]| {
        routes
            .iter()
            .fold(
                RouteSet::gateway::<ProbeState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway),
                |builder, (path, route)| builder.route(http::Method::POST, path, ok, *route),
            )
            .build()
    };
    for routes in [
        vec![("/messages", public)],
        vec![("/messages", verified), ("/models", public)],
    ] {
        assert!(
            GatewayRouteDecl::new(declare(&routes))
                .verified_by_handler()
                .handler_verification_unbacked(),
            "{routes:?}"
        );
    }
    let whole = [("/messages", verified), ("/models", verified)];
    assert!(
        !GatewayRouteDecl::new(declare(&whole))
            .verified_by_handler()
            .handler_verification_unbacked()
    );
    assert!(
        !GatewayRouteDecl::new(declare(&[("/messages", public)])).handler_verification_unbacked(),
        "a kernel-verified declaration leaves its routes to the kernel verifier"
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
