//! Forged admission handoffs: route sets and gateway routes stamped with any
//! owner, assembled through the hidden facade constructor.

use systemprompt_extension::admitted::{
    AdmittedGatewayRoute, AdmittedMember, AdmittedParts, AdmittedRouteSet,
};
use systemprompt_extension::contribute::ContributionSink;
use systemprompt_extension::reserved::PrivilegedShape;
use systemprompt_extension::router::{
    Allowance, ApiBase, BasePath, BaseRef, BodyLimit, GatewayPath, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{
    Admitted, ExtensionMetadata, FromState, HandleId, MissingDependency, RateBudget, RateLimit,
    Resolved, RouteGroup, StandingTag,
};
use systemprompt_identifiers::ExtensionId;

#[derive(Clone)]
pub(super) struct ProbeState;

impl FromState for ProbeState {
    fn from_state(_r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self)
    }
}

pub(super) async fn ok() -> &'static str {
    "ok"
}

pub(super) const PLAIN_LIMITS: RouteLimits = RouteLimits {
    rate: RateLimit::new("probe", RateBudget::Contexts),
    body: BodyLimit::Default,
};

pub(super) fn entry(
    owner: &'static str,
    base: BaseRef,
    allowance: Allowance,
) -> &'static PrivilegedShape {
    systemprompt_test_fixtures::reservations()
        .shapes()
        .find(|e| e.owner == owner && e.base == base && e.allowance == allowance)
        .expect("the privileged shape is listed")
}

pub(super) const fn spec_of(entry: &PrivilegedShape) -> RouteSpec {
    RouteSpec::new(entry.shape.policy, entry.shape.context, entry.shape.limits)
}

pub(super) fn set(
    base: BasePath,
    group: RouteGroup,
    routes: &[(http::Method, &'static str, RouteSpec)],
) -> RouteSet {
    routes
        .iter()
        .fold(
            RouteSet::at::<ProbeState>(base, group),
            |builder, (method, path, spec)| builder.route(method.clone(), path, ok, *spec),
        )
        .build()
}

pub(super) fn gateway_set(
    path: GatewayPath,
    group: RouteGroup,
    routes: &[(http::Method, &'static str, RouteSpec)],
) -> RouteSet {
    routes
        .iter()
        .fold(
            RouteSet::gateway::<ProbeState>(path, group),
            |builder, (method, path, spec)| builder.route(method.clone(), path, ok, *spec),
        )
        .build()
}

pub(super) fn routed(owner: &str, set: RouteSet, handles: Vec<HandleId>) -> AdmittedRouteSet {
    AdmittedRouteSet {
        owner: ExtensionId::new(owner),
        standing: StandingTag::Core,
        set,
        handles,
    }
}

pub(super) fn forged(
    routes: Vec<AdmittedRouteSet>,
    gateway_routes: Vec<AdmittedGatewayRoute>,
) -> Admitted {
    Admitted::__from_facade(AdmittedParts {
        reservations: systemprompt_test_fixtures::reservations(),
        withheld: Vec::new(),
        unadmitted: Vec::new(),
        members: Vec::new(),
        routes,
        gateway_routes,
        site_fallback: None,
    })
}

pub(super) fn forged_standing(
    owner: &'static str,
    standing: StandingTag,
    gateway_routes: Vec<AdmittedGatewayRoute>,
) -> Admitted {
    Admitted::__from_facade(AdmittedParts {
        reservations: systemprompt_test_fixtures::reservations(),
        withheld: Vec::new(),
        unadmitted: Vec::new(),
        members: vec![AdmittedMember {
            owner: ExtensionId::new(owner),
            metadata: ExtensionMetadata {
                id: owner,
                name: owner,
                version: "0.0.1",
            },
            standing,
            sink: ContributionSink::default(),
            secret_grants: Vec::new(),
        }],
        routes: Vec::new(),
        gateway_routes,
        site_fallback: None,
    })
}

pub(super) const ANALYTICS: BasePath = BasePath::Api(ApiBase::Analytics);

pub(super) fn analytics_set() -> RouteSet {
    let shape = entry(
        "analytics-http",
        BaseRef::Path(ANALYTICS),
        Allowance::ReservedPrefix,
    );
    set(
        ANALYTICS,
        shape.group,
        &[(http::Method::GET, "/stream", spec_of(shape))],
    )
}
