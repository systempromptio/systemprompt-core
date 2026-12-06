//! What a route set selects beyond its per-route specs is a core member's:
//! admission refuses an install's set that selects a protection layer, a
//! token gate, a response contract, a step-up, a provided-value condition, a
//! named body limit or the unthrottled rate, and admits the same routes
//! without the selection; the same-origin scope and the role hold are
//! protection layers like the others. A route naming a body limit its set never
//! registers, a step-up selected before any route, and a token gate whose mark
//! is sealed to another verifier, are refused when the set is read. A gateway
//! declaration selecting a protection layer or a step-up is refused, and one at
//! the own-prefixes claim with no gateway conferral is refused.

use axum::middleware::Next;
use systemprompt::CompositionError;
use systemprompt_extension::router::{
    BodyLimit, GatewayPath, GatewayRouteDecl, NamedBodyLimit, ProvidedValue, ResponseContract,
    RouteCondition, RouteLimits, RouteSet, RouteSetBuilder, RouteSpec, StepUp, StepUpWindow,
    TokenGateDecl, UploadTokenMark,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, ContributionError, HandlerVerifier, ProtectionLayer, RateLimit,
    RouteGroup,
};

use crate::probe::{EXT_BASE, PLAIN, PLAIN_LIMITS, Probe, ProbeState, build_with, ok};

const VERIFIED: RouteSpec = RouteSpec::new(
    AuthzPolicy::handler_verified(HandlerVerifier::DocumentDownloadToken),
    ContextKind::HandlerResolved,
    PLAIN_LIMITS,
);

fn builder() -> RouteSetBuilder<ProbeState> {
    RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
}

fn admitted_as_install(set: fn() -> RouteSet) -> Result<(), CompositionError> {
    build_with(Probe::new("probe-install", move |c| {
        c.routes(set());
    }))
    .map(|_| ())
}

fn refused_as_install(set: fn() -> RouteSet, what: &str) {
    let error = admitted_as_install(set).expect_err(what);
    assert!(
        matches!(
            &error,
            CompositionError::SelectionByInstall { owner, base }
                if owner.as_str() == "probe-install" && *base == EXT_BASE
        ),
        "{what}: {error:?}"
    );
}

#[test]
fn an_install_set_selecting_a_protection_layer_is_refused() {
    refused_as_install(
        || {
            builder()
                .layer(ProtectionLayer::RefuseFileManagedClientWrites)
                .route(http::Method::GET, "/x", ok, PLAIN)
                .build()
        },
        "a protection layer is a core member's",
    );
}

#[test]
fn an_install_set_selecting_a_request_context_layer_is_refused() {
    refused_as_install(
        || {
            builder()
                .layer(ProtectionLayer::SameOriginActorScope)
                .route(http::Method::GET, "/x", ok, PLAIN)
                .build()
        },
        "the same-origin scope is a core member's",
    );
    refused_as_install(
        || {
            builder()
                .layer(ProtectionLayer::RoleHold)
                .route(http::Method::GET, "/x", ok, PLAIN)
                .build()
        },
        "the role hold is a core member's",
    );
}

#[test]
fn an_install_set_selecting_a_token_gate_is_refused() {
    refused_as_install(
        || {
            builder()
                .token_gated(
                    TokenGateDecl::user(HandlerVerifier::DocumentDownloadToken, ContextKind::User),
                    |_state, request, next: Next| next.run(request),
                )
                .route(http::Method::GET, "/x", ok, VERIFIED)
                .build()
        },
        "a token gate is a core member's",
    );
}

#[test]
fn an_install_set_selecting_a_response_contract_is_refused() {
    refused_as_install(
        || {
            builder()
                .normalised(
                    ResponseContract::ManagedConsumer,
                    |_state, request, next: Next| next.run(request),
                )
                .route(http::Method::GET, "/x", ok, PLAIN)
                .build()
        },
        "a response contract is a core member's",
    );
}

#[test]
fn an_install_route_declaring_the_unthrottled_rate_is_refused() {
    refused_as_install(
        || {
            let limits = RouteLimits {
                rate: RateLimit::unthrottled(),
                body: BodyLimit::Default,
            };
            builder()
                .route(
                    http::Method::GET,
                    "/x",
                    ok,
                    RouteSpec::new(AuthzPolicy::user(), ContextKind::User, limits),
                )
                .build()
        },
        "the unthrottled rate is a core member's",
    );
}

#[test]
fn an_install_route_declaring_a_named_body_limit_is_refused() {
    refused_as_install(
        || {
            let limits = RouteLimits {
                rate: PLAIN_LIMITS.rate,
                body: BodyLimit::Named(NamedBodyLimit::DriveUpload),
            };
            builder()
                .named_limit(NamedBodyLimit::DriveUpload, |_state| 1024)
                .route(
                    http::Method::GET,
                    "/x",
                    ok,
                    RouteSpec::new(AuthzPolicy::user(), ContextKind::User, limits),
                )
                .build()
        },
        "a named body limit is a core member's",
    );
}

#[test]
fn a_route_naming_a_body_limit_its_set_never_registers_is_refused() {
    let error = admitted_as_install(|| {
        let limits = RouteLimits {
            rate: PLAIN_LIMITS.rate,
            body: BodyLimit::Named(NamedBodyLimit::DriveUpload),
        };
        builder()
            .named_limit(NamedBodyLimit::UploadPart, |_state| 1024)
            .route(
                http::Method::GET,
                "/x",
                ok,
                RouteSpec::new(AuthzPolicy::user(), ContextKind::User, limits),
            )
            .build()
    })
    .expect_err("an unregistered named limit is refused");
    assert!(
        matches!(
            &error,
            CompositionError::Contribution {
                owner,
                source: ContributionError::UnregisteredBodyLimit(NamedBodyLimit::DriveUpload),
            } if owner.as_str() == "probe-install"
        ),
        "{error:?}"
    );
}

const RECENT_SIGN_IN: StepUp = StepUp::RecentSignIn(StepUpWindow::UiSession);

#[test]
fn an_install_route_selecting_a_step_up_is_refused() {
    refused_as_install(
        || {
            builder()
                .route(http::Method::DELETE, "/x", ok, PLAIN)
                .step_up(RECENT_SIGN_IN)
                .build()
        },
        "a step-up is a core member's",
    );
}

#[test]
fn an_install_set_waiting_on_a_provided_value_is_refused() {
    refused_as_install(
        || {
            builder()
                .when(RouteCondition::Provided(ProvidedValue::LivePages))
                .route(http::Method::GET, "/x", ok, PLAIN)
                .build()
        },
        "a provided-value condition is a core member's",
    );
}

#[test]
fn a_step_up_selected_before_any_route_is_refused() {
    let error = admitted_as_install(|| {
        builder()
            .step_up(RECENT_SIGN_IN)
            .route(http::Method::DELETE, "/x", ok, PLAIN)
            .build()
    })
    .expect_err("a step-up names the route declared before it");
    assert!(
        matches!(
            &error,
            CompositionError::Contribution {
                owner,
                source: ContributionError::StepUpWithoutRoute,
            } if owner.as_str() == "probe-install"
        ),
        "{error:?}"
    );
}

#[test]
fn a_token_gate_whose_mark_is_sealed_to_another_verifier_is_refused() {
    let error = admitted_as_install(|| {
        builder()
            .token_gated_marking::<UploadTokenMark<()>, _, _>(
                TokenGateDecl::user(HandlerVerifier::DocumentDownloadToken, ContextKind::User),
                |_state, request, next: Next| next.run(request),
            )
            .route(http::Method::GET, "/x", ok, VERIFIED)
            .build()
    })
    .expect_err("an upload mark does not mark a download gate's requests");
    assert!(
        matches!(
            &error,
            CompositionError::Contribution {
                owner,
                source: ContributionError::TokenMarkVerifier {
                    mark: HandlerVerifier::DocumentUploadToken,
                    gate: HandlerVerifier::DocumentDownloadToken,
                },
            } if owner.as_str() == "probe-install"
        ),
        "{error:?}"
    );
}

fn gateway_refusal(decl: fn() -> GatewayRouteDecl) -> CompositionError {
    build_with(Probe::new("probe-install", move |c| {
        c.gateway_route(decl());
    }))
    .map(|_| ())
    .expect_err("admission refuses the gateway declaration")
}

#[test]
fn a_gateway_declaration_selecting_a_protection_layer_is_refused() {
    let error = gateway_refusal(|| {
        GatewayRouteDecl::new(
            RouteSet::gateway::<ProbeState>(
                GatewayPath::BridgeNotifications,
                RouteGroup::Extensions,
            )
            .layer(ProtectionLayer::RefuseFileManagedClientWrites)
            .route(http::Method::POST, "/bridge/notifications/read", ok, PLAIN)
            .build(),
        )
    });
    assert!(
        matches!(
            &error,
            CompositionError::GatewayRouteSelection { owner } if owner.as_str() == "probe-install"
        ),
        "{error:?}"
    );
}

#[test]
fn a_gateway_declaration_selecting_a_request_context_layer_is_refused() {
    for error in [
        gateway_refusal(|| {
            GatewayRouteDecl::new(
                RouteSet::gateway::<ProbeState>(
                    GatewayPath::BridgeNotifications,
                    RouteGroup::Extensions,
                )
                .layer(ProtectionLayer::SameOriginActorScope)
                .route(http::Method::POST, "/bridge/notifications/read", ok, PLAIN)
                .build(),
            )
        }),
        gateway_refusal(|| {
            GatewayRouteDecl::new(
                RouteSet::gateway::<ProbeState>(
                    GatewayPath::BridgeNotifications,
                    RouteGroup::Extensions,
                )
                .layer(ProtectionLayer::RoleHold)
                .route(http::Method::POST, "/bridge/notifications/read", ok, PLAIN)
                .build(),
            )
        }),
    ] {
        assert!(
            matches!(
                &error,
                CompositionError::GatewayRouteSelection { owner }
                    if owner.as_str() == "probe-install"
            ),
            "{error:?}"
        );
    }
}

#[test]
fn a_gateway_declaration_selecting_a_step_up_is_refused() {
    let error = gateway_refusal(|| {
        GatewayRouteDecl::new(
            RouteSet::gateway::<ProbeState>(
                GatewayPath::BridgeNotifications,
                RouteGroup::Extensions,
            )
            .route(http::Method::POST, "/bridge/notifications/read", ok, PLAIN)
            .step_up(RECENT_SIGN_IN)
            .build(),
        )
    });
    assert!(
        matches!(
            &error,
            CompositionError::GatewayRouteSelection { owner } if owner.as_str() == "probe-install"
        ),
        "{error:?}"
    );
}

#[test]
fn an_own_prefixes_declaration_without_a_gateway_conferral_is_refused() {
    let error = gateway_refusal(|| {
        GatewayRouteDecl::new(
            RouteSet::gateway::<ProbeState>(GatewayPath::OwnPrefixes, RouteGroup::Extensions)
                .route(http::Method::POST, "/otel/probe", ok, PLAIN)
                .build(),
        )
    });
    assert!(
        matches!(
            &error,
            CompositionError::UnlistedGatewayRoute { owner } if owner.as_str() == "probe-install"
        ),
        "{error:?}"
    );
}

#[test]
fn the_same_install_routes_without_a_selection_are_admitted() {
    admitted_as_install(|| builder().route(http::Method::GET, "/x", ok, PLAIN).build())
        .expect("negative control: a plain install set at an extension base is admitted");
}
