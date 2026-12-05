//! The kernel's re-check of what a route set selects, and the mount's plan
//! against the set's declaration: a layer at a base another member holds, a
//! token gate a route's verifier does not name, and an install's route
//! declaring the unthrottled rate or a named body limit are refused; a set's
//! declared cells equal the cells of the plan the enumerating mount applies.
//! That the mount applies each planned word is proved through a real mount
//! (`selection_mount`).

use axum::middleware::Next;
use systemprompt_api::services::middleware::{MountError, RoutePlan, recheck, route_plan};
use systemprompt_extension::admitted::AdmittedRouteSet;
use systemprompt_extension::router::{
    Allowance, ApiBase, BasePath, BaseRef, BodyLimit, NamedBodyLimit, ResponseContract,
    RouteCondition, RouteDef, RouteLimits, RouteSet, RouteSpec, TokenGateDecl, WebBase, holds_base,
    holds_routes,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, ProtectionLayer, RateLimit, RouteGroup, StandingTag,
};
use systemprompt_identifiers::ExtensionId;

use super::forge::{ANALYTICS, PLAIN_LIMITS, ProbeState, entry, forged, ok, routed, spec_of};

fn analytics_spec() -> RouteSpec {
    spec_of(entry(
        "analytics-http",
        BaseRef::Path(ANALYTICS),
        Allowance::ReservedPrefix,
    ))
}

fn layered_analytics() -> RouteSet {
    RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
        .layer(ProtectionLayer::RefuseFileManagedClientWrites)
        .route(http::Method::GET, "/stream", ok, analytics_spec())
        .build()
}

#[test]
fn a_layer_at_a_base_another_member_holds_is_refused() {
    let outcome = recheck(&forged(
        vec![routed("content-http", layered_analytics(), vec![])],
        vec![],
    ));
    assert!(
        matches!(
            &outcome,
            Err(MountError::SelectionOnUnownedBase { base, owner })
                if *base == ANALYTICS && owner.as_str() == "content-http"
        ),
        "{outcome:?}"
    );
    assert!(
        recheck(&forged(
            vec![routed("analytics-http", layered_analytics(), vec![])],
            vec![],
        ))
        .is_ok(),
        "negative control: the member that holds the base selects a layer there"
    );
}

#[test]
fn a_token_gate_a_route_does_not_name_is_refused() {
    let set = RouteSet::at::<ProbeState>(ANALYTICS, RouteGroup::ContentAndMisc)
        .token_gated(
            TokenGateDecl::user(HandlerVerifier::DocumentDownloadToken, ContextKind::User),
            |_state, request, next: Next| next.run(request),
        )
        .route(http::Method::GET, "/stream", ok, analytics_spec())
        .build();
    let outcome = recheck(&forged(vec![routed("analytics-http", set, vec![])], vec![]));
    assert!(
        matches!(&outcome, Err(MountError::TokenGateMismatch { .. })),
        "{outcome:?}"
    );
}

#[test]
fn an_install_route_declaring_the_unthrottled_rate_is_refused() {
    let base = BasePath::Api(ApiBase::Extension("/api/probe"));
    let limits = RouteLimits {
        rate: RateLimit::unthrottled(),
        body: BodyLimit::Default,
    };
    let set = RouteSet::at::<ProbeState>(base, RouteGroup::Extensions)
        .route(
            http::Method::GET,
            "/x",
            ok,
            RouteSpec::new(AuthzPolicy::user(), ContextKind::User, limits),
        )
        .build();
    let install = AdmittedRouteSet {
        owner: ExtensionId::new("probe-install"),
        standing: StandingTag::Install,
        set,
        handles: Vec::new(),
    };
    let outcome = recheck(&forged(vec![install], vec![]));
    assert!(
        matches!(&outcome, Err(MountError::SelectionByInstall { .. })),
        "{outcome:?}"
    );
}

#[test]
fn an_install_route_declaring_a_named_body_limit_is_refused() {
    let base = BasePath::Api(ApiBase::Extension("/api/probe"));
    let limits = RouteLimits {
        rate: PLAIN_LIMITS.rate,
        body: BodyLimit::Named(NamedBodyLimit::DriveUpload),
    };
    let set = RouteSet::at::<ProbeState>(base, RouteGroup::Extensions)
        .named_limit(NamedBodyLimit::DriveUpload, |_state| 1024)
        .route(
            http::Method::POST,
            "/x",
            ok,
            RouteSpec::new(AuthzPolicy::user(), ContextKind::User, limits),
        )
        .build();
    let install = AdmittedRouteSet {
        owner: ExtensionId::new("probe-install"),
        standing: StandingTag::Install,
        set,
        handles: Vec::new(),
    };
    let outcome = recheck(&forged(vec![install], vec![]));
    assert!(
        matches!(
            &outcome,
            Err(MountError::SelectionByInstall { owner, .. }) if owner.as_str() == "probe-install"
        ),
        "{outcome:?}"
    );
}

#[test]
fn a_base_is_held_through_the_most_specific_row_covering_it_by_its_reach() {
    let table = systemprompt_test_fixtures::reservations();
    assert!(holds_base(table, "/api/v1/webhook", "agent-http"));
    assert!(holds_base(table, "/api/v1/mcp/executions", "mcp-http"));
    assert!(
        holds_base(table, "/api/v1/core/oauth/clients", "identity-http"),
        "a subtree row covers the bases below it"
    );
    assert!(
        !holds_base(table, "/api/v1/mcp/executions", "agent-http"),
        "a row another member holds is not held"
    );
    assert!(
        holds_base(table, "/api/v1/consumer-devices", "marketplace-http"),
        "a prefix row holds the bases its text reaches"
    );
    assert!(
        !holds_base(table, "/api/v1/consumer-devices", "agent-http"),
        "a prefix row's text reach is held by its owner alone"
    );
}

const ROOT_SPEC: RouteSpec =
    RouteSpec::new(AuthzPolicy::public(), ContextKind::Public, PLAIN_LIMITS);

fn root_set(paths: &[&'static str]) -> RouteSet {
    paths
        .iter()
        .fold(
            RouteSet::at::<ProbeState>(BasePath::Web(WebBase::Root), RouteGroup::WellKnown),
            |set, path| set.route(http::Method::GET, *path, ok, ROOT_SPEC),
        )
        .build()
}

#[test]
fn a_root_set_is_held_when_each_route_lies_in_a_row_its_owner_holds() {
    let table = systemprompt_test_fixtures::reservations();
    let cards = root_set(&[
        "/.well-known/agent-card.json",
        "/.well-known/agent-cards",
        "/.well-known/agent-cards/{agent_name}",
    ]);
    assert!(!holds_base(table, "/", "agent-http"));
    assert!(holds_routes(
        table,
        cards.base(),
        cards.defs(),
        "agent-http"
    ));
    assert!(
        !holds_routes(table, cards.base(), cards.defs(), "content-http"),
        "rows another member holds are not held"
    );
    let wider = root_set(&["/.well-known/agent-card.json", "/.well-known/jwks.json"]);
    assert!(
        !holds_routes(table, wider.base(), wider.defs(), "agent-http"),
        "one route under the kernel's own row withholds the set"
    );
}

#[test]
fn the_kernel_refuses_an_unthrottled_root_set_with_a_route_under_a_kernel_row() {
    let unthrottled = RouteSpec::new(
        AuthzPolicy::public(),
        ContextKind::Public,
        RouteLimits {
            rate: RateLimit::unthrottled(),
            body: BodyLimit::Default,
        },
    );
    let set = RouteSet::at::<ProbeState>(BasePath::Web(WebBase::Root), RouteGroup::WellKnown)
        .route(
            http::Method::GET,
            "/.well-known/agent-card.json",
            ok,
            unthrottled,
        )
        .route(http::Method::GET, "/.well-known/jwks.json", ok, unthrottled)
        .build();
    let outcome = recheck(&forged(
        vec![AdmittedRouteSet {
            owner: ExtensionId::new("agent-http"),
            standing: StandingTag::Core,
            set,
            handles: Vec::new(),
        }],
        vec![],
    ));
    assert!(
        matches!(
            &outcome,
            Err(MountError::SelectionOnUnownedBase { owner, .. }) if owner.as_str() == "agent-http"
        ),
        "{outcome:?}"
    );
}

fn declared_cells(set: &RouteSet, def: &RouteDef) -> String {
    let allowed = set
        .token_gate()
        .map_or(def.spec.policy, |_gate| TokenGateDecl::policy())
        .allowed()
        .to_vec();
    let context = set.token_gate().map_or_else(
        || format!("{:?}", def.spec.context),
        |gate| format!("{:?}>{:?}", def.spec.context, gate.context),
    );
    let rate = (!def.spec.limits.rate.is_unthrottled()).then_some(def.spec.limits.rate);
    format!(
        "{allowed:?}|{:?}|{context}|{rate:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        def.spec.policy.handler_verifier(),
        def.spec.limits.body,
        set.token_gate().map(|gate| gate.verifier),
        set.layers(),
        set.contract(),
        set.conditions(),
    )
}

fn applied_cells(plan: &RoutePlan) -> String {
    let allowed = plan
        .inner
        .as_ref()
        .map_or(plan.outer.policy, |inner| inner.policy)
        .allowed()
        .to_vec();
    let context = plan.inner.as_ref().map_or_else(
        || format!("{:?}", plan.outer.context),
        |inner| format!("{:?}>{:?}", plan.outer.context, inner.context),
    );
    let verifier = plan.outer.policy.handler_verifier();
    format!(
        "{allowed:?}|{verifier:?}|{context}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        plan.outer.rate_limit,
        plan.body,
        plan.token_gate.map(|gate| gate.verifier),
        plan.outer.layers,
        plan.contract,
        plan.conditions,
    )
}

fn gated_documents() -> RouteSet {
    let spec = RouteSpec::new(
        AuthzPolicy::handler_verified(HandlerVerifier::DocumentDownloadToken),
        ContextKind::HandlerResolved,
        PLAIN_LIMITS,
    );
    RouteSet::at::<ProbeState>(
        BasePath::Api(ApiBase::Documents),
        RouteGroup::ContentAndMisc,
    )
    .token_gated(
        TokenGateDecl::user(HandlerVerifier::DocumentDownloadToken, ContextKind::UserUi),
        |_state, request, next: Next| next.run(request),
    )
    .normalised(
        ResponseContract::ManagedConsumer,
        |_state, request, next: Next| next.run(request),
    )
    .when(RouteCondition::DocumentsEnabled)
    .layer(ProtectionLayer::RefuseFileManagedClientWrites)
    .route(http::Method::GET, "/{id}", ok, spec)
    .build()
}

#[test]
fn the_plan_the_mount_applies_carries_every_declared_cell() {
    let set = gated_documents();
    let def = &set.defs()[0];
    assert_eq!(
        declared_cells(&set, def),
        applied_cells(&route_plan(&set, def))
    );
    let plain = layered_analytics();
    let def = &plain.defs()[0];
    assert_eq!(
        declared_cells(&plain, def),
        applied_cells(&route_plan(&plain, def))
    );
}
