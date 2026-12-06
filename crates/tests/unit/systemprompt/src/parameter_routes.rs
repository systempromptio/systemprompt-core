//! The every-method route at a parameterised path and the trailing-slash
//! path.
//!
//! An every-method route answers every method on exactly the requests
//! its pattern matches; it is a core word, held only where the declaring
//! member's own non-exact row holds the literal head of its full path and no
//! other owner's row lies at or below that head, and it overlaps a def only at
//! its own full path. A trailing-slash path is its own exact route beside the
//! slashless form, and only a core member declares one. The two proxy rate
//! scopes keep the hand mounts' one bucket across every proxy route and are
//! held only by the holder of the agents or MCP base.

use systemprompt::CompositionError;
use systemprompt_extension::reserved::{ReservationParts, Reservations, ReservedPath};
use systemprompt_extension::router::{
    ApiBase, BasePath, BaseRef, BodyLimit, RouteDef, RouteLimits, RouteMethod, RoutePath, RouteSet,
    RouteSpec, ScopeAnchor, WebBase, first_overlap, foreign_rate_scope, holds_parameter_subtrees,
    shared_scope_anchor,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, ContributionError, RateBudget, RateLimit, RouteGroup, SharedRateScope,
};

use crate::probe::{EXT_BASE, PLAIN, Probe, ProbeState, build_with, ok};

const CORE: &str = "probe-core";

fn table(paths: &'static [ReservedPath]) -> Reservations {
    Reservations::__from_facade(ReservationParts {
        paths,
        ..ReservationParts::default()
    })
}

fn proxy_set() -> RouteSet {
    RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Agent)
        .route_any("/{service_name}", ok, PLAIN)
        .route_any("/{service_name}/{*path}", ok, PLAIN)
        .build()
}

fn def(method: RouteMethod, path: &'static str) -> RouteDef {
    RouteDef {
        method,
        path: RoutePath::parse(path).expect("the path is well formed"),
        spec: PLAIN,
        openapi: None,
    }
}

fn get(path: &'static str) -> RouteDef {
    def(RouteMethod::One(http::Method::GET), path)
}

fn any(path: &'static str) -> RouteDef {
    def(RouteMethod::Any, path)
}

fn overlap(defs: &[RouteDef]) -> bool {
    let base = BaseRef::Path(EXT_BASE);
    first_overlap(defs.iter().map(|def| (base, def))).is_some()
}

#[test]
fn an_every_method_route_is_recorded_as_any_at_its_pattern_and_is_no_service() {
    let set = proxy_set();
    assert_eq!(set.defs().len(), 2);
    for def in set.defs() {
        assert_eq!(def.method, RouteMethod::Any);
        assert_eq!(def.method.to_string(), "ANY");
        assert!(def.is_every_method());
        assert!(!def.is_service());
    }
    assert!(set.selects_core_only());
}

#[test]
fn an_every_method_route_at_a_literal_path_is_refused_when_declared() {
    let error = build_with(Probe::new("probe-install", |c| {
        c.routes(
            RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
                .route_any("/literal", ok, PLAIN)
                .build(),
        );
    }))
    .expect_err("an every-method route names a parameter");
    assert!(
        matches!(
            &error,
            CompositionError::Contribution { source: ContributionError::InvalidPath(path), .. }
                if *path == "/literal"
        ),
        "{error:?}"
    );
}

#[test]
fn an_install_cannot_declare_an_every_method_route() {
    let error = build_with(Probe::new("probe-install", |c| {
        c.routes(proxy_set());
    }))
    .expect_err("the every-method route is a core word");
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
fn the_subtree_is_held_by_the_declaring_members_own_prefix_row() {
    const ROWS: &[ReservedPath] = &[ReservedPath::prefix(CORE, "/api/probe")];
    let set = proxy_set();
    assert!(holds_parameter_subtrees(
        table(ROWS),
        set.base(),
        set.defs(),
        CORE
    ));
    assert!(!holds_parameter_subtrees(
        table(ROWS),
        set.base(),
        set.defs(),
        "probe-other"
    ));
}

#[test]
fn an_exact_row_does_not_hold_the_subtree() {
    const ROWS: &[ReservedPath] = &[ReservedPath::exact(CORE, "/api/probe")];
    let set = proxy_set();
    assert!(!holds_parameter_subtrees(
        table(ROWS),
        set.base(),
        set.defs(),
        CORE
    ));
}

#[test]
fn another_owners_row_below_the_head_withholds_the_subtree() {
    const ROWS: &[ReservedPath] = &[
        ReservedPath::prefix(CORE, "/api/probe"),
        ReservedPath::exact("probe-other", "/api/probe/registry"),
    ];
    let set = proxy_set();
    assert!(!holds_parameter_subtrees(
        table(ROWS),
        set.base(),
        set.defs(),
        CORE
    ));
}

#[test]
fn the_declaring_members_own_nested_rows_keep_the_subtree() {
    const ROWS: &[ReservedPath] = &[
        ReservedPath::prefix(CORE, "/api/probe"),
        ReservedPath::exact(CORE, "/api/probe/registry"),
        ReservedPath::subtree(CORE, "/api/probe/executions"),
    ];
    let set = proxy_set();
    assert!(holds_parameter_subtrees(
        table(ROWS),
        set.base(),
        set.defs(),
        CORE
    ));
}

#[test]
fn a_pattern_with_no_literal_head_is_never_held() {
    const ROWS: &[ReservedPath] = &[ReservedPath::prefix(CORE, "/api/probe")];
    let root = BaseRef::Path(BasePath::Web(WebBase::Root));
    assert!(!holds_parameter_subtrees(
        table(ROWS),
        root,
        &[any("/{anything}")],
        CORE
    ));
}

#[test]
fn a_mid_segment_parameter_cuts_the_head_back_to_the_last_whole_segment() {
    const ROWS: &[ReservedPath] = &[
        ReservedPath::prefix(CORE, "/api/v1/agents"),
        ReservedPath::prefix("probe-other", "/api/v1/agentsx"),
    ];
    const OWN: &[ReservedPath] = &[ReservedPath::prefix(CORE, "/api/v1/agents")];
    let root = BaseRef::Path(BasePath::Web(WebBase::Root));
    for rows in [ROWS, OWN] {
        assert!(!holds_parameter_subtrees(
            table(rows),
            root,
            &[any("/api/v1/agents{id}")],
            CORE
        ));
    }
    assert!(holds_parameter_subtrees(
        table(OWN),
        root,
        &[any("/api/v1/agents/{id}")],
        CORE
    ));
}

#[test]
fn each_proxy_subtree_is_held_by_its_member_and_by_no_other_owner() {
    let reservations = systemprompt::composition::reservations();
    for (base, owner, foreign) in [
        (BasePath::Api(ApiBase::Agents), "agent-http", "mcp-http"),
        (BasePath::Api(ApiBase::Mcp), "mcp-http", "agent-http"),
    ] {
        for path in ["/{service_name}", "/{service_name}/{*path}"] {
            assert!(
                holds_parameter_subtrees(reservations, BaseRef::Path(base), &[any(path)], owner),
                "{owner} holds {path} below its own base"
            );
            for other in [foreign, "kernel", "gateway-http", "an-install"] {
                assert!(
                    !holds_parameter_subtrees(
                        reservations,
                        BaseRef::Path(base),
                        &[any(path)],
                        other
                    ),
                    "{other} does not hold {path} below {owner}'s base"
                );
            }
        }
    }
}

#[test]
fn an_every_method_route_overlaps_only_at_its_own_full_path() {
    assert!(!overlap(&[
        any("/{service_name}"),
        any("/{service_name}/{*path}")
    ]));
    assert!(!overlap(&[
        get("/{service_name}/mcp/.well-known/oauth-protected-resource"),
        any("/{service_name}/{*path}"),
    ]));
    assert!(overlap(&[any("/{service_name}"), get("/{service_name}")]));
    assert!(overlap(&[get("/{service_name}"), any("/{service_name}")]));
    assert!(overlap(&[any("/{service_name}"), any("/{other}")]));
}

#[test]
fn a_trailing_slash_path_is_its_own_exact_route() {
    assert!(RoutePath::parse("/.well-known/openid-configuration/").is_ok());
    assert!(RoutePath::parse("//").is_err());
    assert!(RoutePath::parse("/{id}/").is_err());
    assert!(RoutePath::parse("/a//").is_err());
    assert!(!RoutePath::parse("/a/").expect("valid").is_service_prefix());
    assert!(!overlap(&[get("/a/b"), get("/a/b/")]));
    assert!(overlap(&[get("/a/b/"), get("/a/b/")]));
    assert!(
        BasePath::Api(ApiBase::Extension("/api/probe/"))
            .validate()
            .is_err()
    );
}

#[test]
fn an_install_cannot_declare_a_trailing_slash_path() {
    let error = build_with(Probe::new("probe-install", |c| {
        c.routes(
            RouteSet::at::<ProbeState>(EXT_BASE, RouteGroup::Extensions)
                .route(http::Method::GET, "/doc/", ok, PLAIN)
                .build(),
        );
    }))
    .expect_err("a trailing-slash path is a core word");
    assert!(
        matches!(
            &error,
            CompositionError::SelectionByInstall { owner, base }
                if owner.as_str() == "probe-install" && *base == EXT_BASE
        ),
        "{error:?}"
    );
}

const MCP_PROXY: RouteSpec = RouteSpec::new(
    AuthzPolicy::authenticated(),
    ContextKind::Mcp,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::McpProxy),
        body: BodyLimit::Default,
    },
);

const AGENT_PROXY: RouteSpec = RouteSpec::new(
    AuthzPolicy::authenticated(),
    ContextKind::A2a,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::AgentProxy),
        body: BodyLimit::Agent,
    },
);

#[test]
fn the_proxy_scopes_keep_the_hand_budgets_and_anchor_at_the_proxy_bases() {
    for (scope, text, budget, label, base) in [
        (
            SharedRateScope::AgentProxy,
            "agents",
            RateBudget::Agents,
            "shared:agents",
            ApiBase::Agents,
        ),
        (
            SharedRateScope::McpProxy,
            "mcp",
            RateBudget::Mcp,
            "shared:mcp",
            ApiBase::Mcp,
        ),
    ] {
        assert_eq!(scope.scope(), text);
        assert_eq!(scope.budget(), budget);
        assert_eq!(scope.label(), label);
        assert!(
            matches!(shared_scope_anchor(scope), ScopeAnchor::Bases(bases) if bases == [base]),
            "{label}"
        );
    }
}

#[test]
fn the_agent_proxy_scope_is_held_by_the_agents_base_holder_alone() {
    const ROWS: &[ReservedPath] = &[ReservedPath::prefix(CORE, "/api/v1/agents-probe")];
    let base = BaseRef::Path(BasePath::Api(ApiBase::Agents));
    let defs = [def(RouteMethod::Any, "/{service_name}")];
    let defs = defs.map(|mut route| {
        route.spec = AGENT_PROXY;
        route
    });
    let reference = systemprompt::composition::reservations();
    assert_eq!(
        foreign_rate_scope(reference, base, &defs, "agent-http"),
        None,
        "agent-http holds /api/v1/agents and draws the proxy scope there"
    );
    for owner in ["mcp-http", "gateway-http"] {
        assert_eq!(
            foreign_rate_scope(reference, base, &defs, owner),
            Some(SharedRateScope::AgentProxy),
            "{owner}: /api/v1/agents is agent-http's"
        );
    }
    assert_eq!(
        foreign_rate_scope(table(ROWS), base, &defs, CORE),
        Some(SharedRateScope::AgentProxy),
        "a row beside the agents base does not hold it"
    );
}

#[test]
fn a_proxy_scope_is_refused_to_another_set_of_the_proxy_holder() {
    const ROWS: &[ReservedPath] = &[
        ReservedPath::prefix("agent-http", "/api/v1/agents"),
        ReservedPath::exact("agent-http", "/api/v1/agents/registry"),
        ReservedPath::prefix("mcp-http", "/api/v1/mcp"),
        ReservedPath::subtree("mcp-http", "/api/v1/mcp/executions"),
    ];
    for (scope, spec, owner, proxy, other) in [
        (
            SharedRateScope::AgentProxy,
            AGENT_PROXY,
            "agent-http",
            ApiBase::Agents,
            ApiBase::AgentsRegistry,
        ),
        (
            SharedRateScope::McpProxy,
            MCP_PROXY,
            "mcp-http",
            ApiBase::Mcp,
            ApiBase::McpExecutions,
        ),
    ] {
        let defs = [def(RouteMethod::Any, "/{service_name}")].map(|mut route| {
            route.spec = spec;
            route
        });
        assert_eq!(
            foreign_rate_scope(
                table(ROWS),
                BaseRef::Path(BasePath::Api(proxy)),
                &defs,
                owner
            ),
            None,
            "{owner}: the proxy's own base draws the scope"
        );
        assert_eq!(
            foreign_rate_scope(
                table(ROWS),
                BaseRef::Path(BasePath::Api(other)),
                &defs,
                owner
            ),
            Some(scope),
            "{owner}: a set at another base it holds does not join the proxy bucket"
        );
    }
}
