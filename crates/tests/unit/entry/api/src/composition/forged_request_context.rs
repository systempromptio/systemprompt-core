//! The kernel's re-check of the two protection layers that read the request
//! context, `SameOriginActorScope` and `RoleHold`: an install selecting one,
//! a core member selecting one at a base another member holds, and a core
//! gateway route selecting one are refused. A token-gated set's plan carries
//! them on the gate's inner user protection, and a set with no gate on the
//! route's own protection.

use axum::middleware::Next;
use systemprompt_api::services::middleware::{MountError, recheck, route_plan};
use systemprompt_extension::admitted::{AdmittedGatewayRoute, AdmittedRouteSet};
use systemprompt_extension::router::{
    Allowance, ApiBase, BasePath, BaseRef, GatewayPath, GatewayRouteDecl, RouteSet, RouteSpec,
    TokenGateDecl,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, ProtectionLayer, RouteGroup, StandingTag,
};
use systemprompt_identifiers::ExtensionId;

use super::forge::{ANALYTICS, PLAIN_LIMITS, ProbeState, entry, forged, ok, routed, spec_of};

const WORDS: [ProtectionLayer; 2] = [
    ProtectionLayer::SameOriginActorScope,
    ProtectionLayer::RoleHold,
];

fn analytics_spec() -> RouteSpec {
    spec_of(entry(
        "analytics-http",
        BaseRef::Path(ANALYTICS),
        Allowance::ReservedPrefix,
    ))
}

fn analytics_with(word: ProtectionLayer) -> RouteSet {
    RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
        .layer(word)
        .route(http::Method::GET, "/stream", ok, analytics_spec())
        .build()
}

#[test]
fn an_install_selecting_a_request_context_layer_is_refused_by_the_kernel() {
    for word in WORDS {
        let install = AdmittedRouteSet {
            owner: ExtensionId::new("probe-install"),
            standing: StandingTag::Install,
            set: analytics_with(word),
            handles: Vec::new(),
        };
        let outcome = recheck(&forged(vec![install], vec![]));
        assert!(
            matches!(&outcome, Err(MountError::SelectionByInstall { .. })),
            "{word:?}: {outcome:?}"
        );
    }
}

#[test]
fn a_request_context_layer_at_a_base_another_member_holds_is_refused() {
    for word in WORDS {
        let outcome = recheck(&forged(
            vec![routed("content-http", analytics_with(word), vec![])],
            vec![],
        ));
        assert!(
            matches!(
                &outcome,
                Err(MountError::SelectionOnUnownedBase { base, owner })
                    if *base == ANALYTICS && owner.as_str() == "content-http"
            ),
            "{word:?}: {outcome:?}"
        );
        assert!(
            recheck(&forged(
                vec![routed("analytics-http", analytics_with(word), vec![])],
                vec![],
            ))
            .is_ok(),
            "negative control: the member that holds the base selects {word:?} there"
        );
    }
}

fn notifications_gateway(word: ProtectionLayer) -> AdmittedGatewayRoute {
    let shape = entry(
        "notifications-http",
        BaseRef::Gateway(GatewayPath::BridgeNotifications),
        Allowance::GatewayRoute,
    );
    let spec = RouteSpec::new(shape.shape.policy, shape.shape.context, shape.shape.limits);
    AdmittedGatewayRoute {
        owner: ExtensionId::new("notifications-http"),
        decl: GatewayRouteDecl::new(
            RouteSet::gateway::<ProbeState>(GatewayPath::BridgeNotifications, shape.group)
                .layer(word)
                .route(http::Method::POST, "/bridge/notifications/read", ok, spec)
                .build(),
        ),
    }
}

#[test]
fn a_core_gateway_route_selecting_a_request_context_layer_is_refused() {
    for word in WORDS {
        let outcome = recheck(&forged(vec![], vec![notifications_gateway(word)]));
        assert!(
            matches!(
                &outcome,
                Err(MountError::GatewayRouteSelection { owner })
                    if owner.as_str() == "notifications-http"
            ),
            "{word:?}: {outcome:?}"
        );
    }
}

fn documents_set(gated: bool) -> RouteSet {
    let documents = RouteSet::at::<ProbeState>(
        BasePath::Api(ApiBase::Documents),
        RouteGroup::ContentAndMisc,
    )
    .layer(ProtectionLayer::SameOriginActorScope)
    .layer(ProtectionLayer::RoleHold);
    if gated {
        documents
            .token_gated(
                TokenGateDecl::user(HandlerVerifier::DocumentDownloadToken, ContextKind::UserUi),
                |_state, request, next: Next| next.run(request),
            )
            .route(
                http::Method::GET,
                "/{id}",
                ok,
                RouteSpec::new(
                    AuthzPolicy::handler_verified(HandlerVerifier::DocumentDownloadToken),
                    ContextKind::HandlerResolved,
                    PLAIN_LIMITS,
                ),
            )
            .build()
    } else {
        documents
            .route(
                http::Method::GET,
                "/{id}",
                ok,
                RouteSpec::new(AuthzPolicy::user(), ContextKind::UserUi, PLAIN_LIMITS),
            )
            .build()
    }
}

#[test]
fn the_request_context_layers_ride_the_protection_that_builds_the_context() {
    let gated = documents_set(true);
    let plan = route_plan(&gated, &gated.defs()[0]);
    assert!(
        plan.outer.layers.is_empty(),
        "outside the gate there is no context yet: {plan:?}"
    );
    assert_eq!(
        plan.inner.as_ref().map(|inner| inner.layers.clone()),
        Some(WORDS.to_vec()),
        "the gate's inner user protection carries both words"
    );
    let plain = documents_set(false);
    let plan = route_plan(&plain, &plain.defs()[0]);
    assert_eq!(plan.outer.layers, WORDS.to_vec());
    assert!(plan.inner.is_none());
}
