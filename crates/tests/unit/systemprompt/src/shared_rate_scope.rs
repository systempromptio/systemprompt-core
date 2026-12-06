//! A shared rate scope is a core member's: admission refuses an install's set
//! whose route draws on one, admits the same route under its own rate limit,
//! and refuses a gateway declaration that draws on one. The scope belongs to
//! the member holding its anchor base: `files-http` holds the documents
//! scope and `analytics-http` does not; `marketplace-http` holds the consumer
//! evidence scope and `files-http` does not. The consumer catalogue condition
//! is `marketplace-http`'s alone, and an install selecting the consumer origin
//! layer is refused. In the reference composition the admin scope is drawn by
//! exactly `identity-http`'s API-key set and the `scheduler`'s admin CLI and
//! services sets, on every one of their routes, and is refused to a member
//! drawing it at a base of the scope it does not hold; the bridge credential
//! scope is drawn by `identity-http`'s handler-verified own-prefixes
//! declaration alone.

use systemprompt::composition::reservations;
use systemprompt::{CompositionError, reference};
use systemprompt_extension::router::{
    ApiBase, BasePath, BaseRef, BodyLimit, GatewayPath, GatewayRouteDecl, GatewayVerification,
    ProvidedValue, RouteCondition, RouteLimits, RouteSet, RouteSpec, ScopeAnchor,
    foreign_rate_scope, shared_scope_anchor, unheld_condition,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, ProtectionLayer, RateLimit, RouteGroup, SharedRateScope,
};

use crate::probe::{EXT_BASE, PLAIN, Probe, ProbeState, build_with, ok, profile};

const SHARED: RouteSpec = RouteSpec::new(
    AuthzPolicy::user(),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::Documents),
        body: BodyLimit::Default,
    },
);

const ADMIN_SHARED: RouteSpec = RouteSpec::new(
    AuthzPolicy::admin(),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::Admin),
        body: BodyLimit::Default,
    },
);

const CONSUMER_SHARED: RouteSpec = RouteSpec::new(
    AuthzPolicy::user(),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::ConsumerEvidence),
        body: BodyLimit::Default,
    },
);

fn install(set: fn() -> RouteSet) -> Result<(), CompositionError> {
    build_with(Probe::new("probe-install", move |c| {
        c.routes(set());
    }))
    .map(|_| ())
}

#[test]
fn an_install_route_drawing_on_a_shared_rate_scope_is_refused() {
    let error = install(|| {
        RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
            .route(http::Method::GET, "/x", ok, SHARED)
            .build()
    })
    .expect_err("a shared rate scope is a core member's");
    assert!(
        matches!(
            &error,
            CompositionError::SelectionByInstall { owner, base }
                if owner.as_str() == "probe-install" && *base == EXT_BASE
        ),
        "{error:?}"
    );
    install(|| {
        RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
            .route(http::Method::GET, "/x", ok, PLAIN)
            .build()
    })
    .expect("negative control: the same route under its own rate limit is admitted");
}

#[test]
fn a_gateway_declaration_drawing_on_a_shared_rate_scope_is_refused() {
    let error = build_with(Probe::new("probe-install", |c| {
        c.gateway_route(GatewayRouteDecl::new(
            RouteSet::gateway::<ProbeState>(
                GatewayPath::BridgeNotifications,
                RouteGroup::Extensions,
            )
            .route(http::Method::POST, "/bridge/notifications/read", ok, SHARED)
            .build(),
        ));
    }))
    .map(|_| ())
    .expect_err("admission refuses the gateway declaration");
    assert!(
        matches!(
            &error,
            CompositionError::GatewayRouteSelection { owner } if owner.as_str() == "probe-install"
        ),
        "{error:?}"
    );
}

#[test]
fn the_documents_scope_belongs_to_the_holder_of_the_documents_base() {
    let admitted = reference()
        .build(&profile(&[]))
        .expect("the reference composition admits");
    let table = admitted.reservations();
    let defs = RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
        .route(http::Method::GET, "/x", ok, SHARED)
        .build();
    assert_eq!(
        shared_scope_anchor(SharedRateScope::Documents),
        ScopeAnchor::Base(BasePath::Api(ApiBase::Documents))
    );
    assert_eq!(
        foreign_rate_scope(table, defs.base(), defs.defs(), "files-http"),
        None
    );
    assert_eq!(
        foreign_rate_scope(table, defs.base(), defs.defs(), "analytics-http"),
        Some(SharedRateScope::Documents)
    );
    let unshared = RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
        .route(http::Method::GET, "/x", ok, PLAIN)
        .build();
    assert_eq!(
        foreign_rate_scope(table, unshared.base(), unshared.defs(), "analytics-http"),
        None,
        "a route under its own rate limit names no shared scope"
    );
}

#[test]
fn an_install_route_drawing_on_the_consumer_evidence_scope_is_refused() {
    let error = install(|| {
        RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
            .route(http::Method::GET, "/x", ok, CONSUMER_SHARED)
            .build()
    })
    .expect_err("the consumer evidence scope is a core member's");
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
fn a_gateway_declaration_drawing_on_the_consumer_evidence_scope_is_refused() {
    let error = build_with(Probe::new("probe-install", |c| {
        c.gateway_route(GatewayRouteDecl::new(
            RouteSet::gateway::<ProbeState>(
                GatewayPath::BridgeNotifications,
                RouteGroup::Extensions,
            )
            .route(
                http::Method::POST,
                "/bridge/notifications/read",
                ok,
                CONSUMER_SHARED,
            )
            .build(),
        ));
    }))
    .map(|_| ())
    .expect_err("admission refuses the gateway declaration");
    assert!(
        matches!(
            &error,
            CompositionError::GatewayRouteSelection { owner } if owner.as_str() == "probe-install"
        ),
        "{error:?}"
    );
}

#[test]
fn the_consumer_evidence_scope_belongs_to_the_holder_of_the_consumer_base() {
    let admitted = reference()
        .build(&profile(&[]))
        .expect("the reference composition admits");
    let table = admitted.reservations();
    let defs = RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
        .route(http::Method::GET, "/x", ok, CONSUMER_SHARED)
        .build();
    assert_eq!(
        shared_scope_anchor(SharedRateScope::ConsumerEvidence),
        ScopeAnchor::Base(BasePath::Api(ApiBase::Consumer))
    );
    assert_eq!(
        foreign_rate_scope(table, defs.base(), defs.defs(), "marketplace-http"),
        None
    );
    assert_eq!(
        foreign_rate_scope(table, defs.base(), defs.defs(), "files-http"),
        Some(SharedRateScope::ConsumerEvidence)
    );
}

#[test]
fn the_consumer_catalogue_condition_is_refused_to_every_member_but_its_holder() {
    let conditions = [RouteCondition::Provided(ProvidedValue::ConsumerCatalog)];
    for owner in ["files-http", "analytics-http", "gateway-http"] {
        assert_eq!(
            unheld_condition(reservations(), &conditions, owner),
            Some(ProvidedValue::ConsumerCatalog),
            "{owner}"
        );
    }
    assert_eq!(
        unheld_condition(reservations(), &conditions, "marketplace-http"),
        None,
        "negative control: the consumer-catalog row's holder holds the condition"
    );
}

#[test]
fn an_install_set_selecting_the_consumer_origin_layer_is_refused() {
    let error = install(|| {
        RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
            .layer(ProtectionLayer::ConsumerOrigin)
            .route(http::Method::GET, "/x", ok, PLAIN)
            .build()
    })
    .expect_err("a protection layer is a core member's");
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
fn the_admin_scope_is_drawn_by_the_api_key_set_and_the_scheduler_admin_sets_alone() {
    let admitted = reference()
        .build(&profile(&[]))
        .expect("the reference composition admits");
    let draws_admin = |route: &&systemprompt_extension::admitted::AdmittedRouteSet| {
        route
            .set
            .defs()
            .iter()
            .any(|def| def.spec.limits.rate.shared_scope == Some(SharedRateScope::Admin))
    };
    let keys = BaseRef::Path(BasePath::Api(ApiBase::AdminApiKeys));
    let cli = BaseRef::Path(BasePath::Api(ApiBase::AdminCli));
    let services = BaseRef::Path(BasePath::Api(ApiBase::AdminServices));
    let mut drawing: Vec<(&str, String)> = admitted
        .routes()
        .iter()
        .filter(draws_admin)
        .map(|route| (route.owner.as_str(), format!("{:?}", route.set.base())))
        .collect();
    drawing.sort_unstable();
    let mut expected = vec![
        ("identity-http", format!("{keys:?}")),
        ("scheduler", format!("{cli:?}")),
        ("scheduler", format!("{services:?}")),
    ];
    expected.sort_unstable();
    assert_eq!(drawing, expected);
    for (base, routes) in [(keys, 3), (cli, 1), (services, 2)] {
        let set = admitted
            .routes()
            .iter()
            .find(|route| route.set.base() == base)
            .unwrap_or_else(|| panic!("the set at {base:?} is admitted"));
        assert_eq!(set.set.defs().len(), routes, "{base:?}");
        assert!(
            set.set.defs().iter().all(|def| {
                def.spec.limits.rate.shared_scope == Some(SharedRateScope::Admin)
                    && def.spec.policy == AuthzPolicy::admin()
                    && def.spec.context == ContextKind::User
            }),
            "every route at {base:?} is admin-only with the user context on the shared admin scope"
        );
    }
    let table = admitted.reservations();
    let at_cli =
        RouteSet::at::<ProbeState>(BasePath::Api(ApiBase::AdminCli), RouteGroup::ContentAndMisc)
            .route(http::Method::POST, "/", ok, ADMIN_SHARED)
            .build();
    assert_eq!(
        foreign_rate_scope(table, at_cli.base(), at_cli.defs(), "scheduler"),
        None
    );
    for owner in ["identity-http", "content-http"] {
        assert_eq!(
            foreign_rate_scope(table, at_cli.base(), at_cli.defs(), owner),
            Some(SharedRateScope::Admin),
            "{owner} does not hold the admin CLI base"
        );
    }
    let at_extension = RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
        .route(http::Method::GET, "/x", ok, ADMIN_SHARED)
        .build();
    assert_eq!(
        foreign_rate_scope(table, at_extension.base(), at_extension.defs(), "scheduler"),
        Some(SharedRateScope::Admin),
        "a base outside the scope's anchors never draws it"
    );
}

#[test]
fn the_bridge_credential_exchange_is_identity_https_handler_verified_declaration() {
    let admitted = reference()
        .build(&profile(&[]))
        .expect("the reference composition admits");
    let drawing: Vec<&str> =
        admitted
            .gateway_routes()
            .iter()
            .filter(|route| {
                route.decl.router.defs().iter().any(|def| {
                    def.spec.limits.rate.shared_scope == Some(SharedRateScope::BridgeAuth)
                })
            })
            .map(|route| route.owner.as_str())
            .collect();
    assert_eq!(drawing, vec!["identity-http"]);
    let route = admitted
        .gateway_routes()
        .iter()
        .find(|route| route.owner.as_str() == "identity-http")
        .expect("identity-http's bridge credential declaration is admitted");
    let decl = &route.decl;
    assert_eq!(decl.path(), Some(GatewayPath::OwnPrefixes));
    assert_eq!(decl.verification(), GatewayVerification::Handler);
    assert!(!decl.handler_verification_unbacked());
    assert_eq!(
        decl.router.conditions(),
        &[RouteCondition::GatewayOperations]
    );
    let mut paths: Vec<&str> = decl
        .router
        .defs()
        .iter()
        .map(|def| def.path.as_str())
        .collect();
    paths.sort_unstable();
    assert_eq!(
        paths,
        vec![
            "/auth/bridge/capabilities",
            "/auth/bridge/oauth-client",
            "/auth/bridge/pat",
            "/auth/bridge/session",
            "/auth/bridge/session-pat",
        ]
    );
    assert!(
        decl.router.defs().iter().all(|def| {
            def.spec.limits.rate.shared_scope == Some(SharedRateScope::BridgeAuth)
                && def.spec.limits.rate.bearer_window
        }),
        "every bridge credential route draws on the shared bridge_auth scope with the bearer window"
    );
    let without = reference()
        .build(&profile(&["identity-http"]))
        .expect("the reference composition admits without identity-http");
    assert!(
        without
            .gateway_routes()
            .iter()
            .all(|route| route.owner.as_str() != "identity-http"),
        "a disabled identity-http declares no bridge credential route"
    );
}
