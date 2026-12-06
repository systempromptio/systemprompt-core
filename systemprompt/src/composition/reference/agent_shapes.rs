//! The `agent-http` member's route shapes.
//!
//! They cover the conversation bases, the agent proxy and its discovery
//! document, the agent registry, the webhook broadcasts, the event streams and
//! the well-known agent cards.
//!
//! At `/api/v1/agents` the proxy routes are authenticated with the A2A
//! context, the agent body limit and the shared `agents` proxy scope, and the
//! discovery document is pinned to a public, unthrottled `GET /`. The registry
//! is pinned to `GET /` inside the member's own proxy namespace, and the agent
//! cards to their three routes at the web root.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::{Method, PrivilegedShape, RoutePin};
use systemprompt_extension::router::{
    Allowance, ApiBase, BasePath, BaseRef, BodyLimit, RouteLimits, WebBase,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, RateBudget, RateLimit, RouteGroup, SharedRateScope,
};
use systemprompt_models::modules::ApiPaths;

use super::core_id::CoreId;
use super::parts::{limits, shape};

const fn agent_user(base: ApiBase, rate: RateLimit) -> PrivilegedShape {
    PrivilegedShape {
        owner: CoreId::AgentHttp.id(),
        base: BaseRef::Path(BasePath::Api(base)),
        group: RouteGroup::Agent,
        allowance: Allowance::ReservedPrefix,
        shape: shape(AuthzPolicy::user(), ContextKind::User, limits(rate)),
        routes: None,
    }
}

pub(crate) const AGENT_REGISTRY_ROUTES: &[RoutePin] = &[(Method::GET, "/")];
pub(crate) const AGENT_DISCOVERY_ROUTES: &[RoutePin] = &[(Method::GET, "/")];
pub(crate) const AGENT_CARD_ROUTES: &[RoutePin] = &[
    (Method::GET, ApiPaths::WELLKNOWN_AGENT_CARD),
    (Method::GET, ApiPaths::WELLKNOWN_AGENT_CARDS),
    (Method::GET, ApiPaths::WELLKNOWN_AGENT_CARD_ROUTE),
];

pub(super) const SHAPES: &[PrivilegedShape] = &[
    PrivilegedShape {
        owner: CoreId::AgentHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Agents)),
        group: RouteGroup::Agent,
        allowance: Allowance::BodyLimit,
        shape: shape(
            AuthzPolicy::authenticated(),
            ContextKind::A2a,
            RouteLimits {
                rate: RateLimit::shared(SharedRateScope::AgentProxy),
                body: BodyLimit::Agent,
            },
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::AgentHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Agents)),
        group: RouteGroup::Discovery,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::public(),
            ContextKind::Public,
            limits(RateLimit::unthrottled()),
        ),
        routes: Some(AGENT_DISCOVERY_ROUTES),
    },
    agent_user(
        ApiBase::CoreContexts,
        RateLimit::new("contexts", RateBudget::Contexts),
    ),
    agent_user(
        ApiBase::CoreTasks,
        RateLimit::new("tasks", RateBudget::Tasks),
    ),
    agent_user(
        ApiBase::CoreArtifacts,
        RateLimit::new("artifacts", RateBudget::Artifacts),
    ),
    PrivilegedShape {
        owner: CoreId::AgentHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::AgentsRegistry)),
        group: RouteGroup::Agent,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::public(),
            ContextKind::Public,
            limits(RateLimit::new("agent_registry", RateBudget::AgentRegistry)),
        ),
        routes: Some(AGENT_REGISTRY_ROUTES),
    },
    PrivilegedShape {
        owner: CoreId::AgentHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Webhook)),
        group: RouteGroup::Agent,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::authenticated(),
            ContextKind::User,
            limits(RateLimit::new("webhook", RateBudget::PerSecond(200))),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::AgentHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Stream)),
        group: RouteGroup::McpAndStream,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::user(),
            ContextKind::User,
            limits(RateLimit::new("stream", RateBudget::Stream)),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::AgentHttp.id(),
        base: BaseRef::Path(BasePath::Web(WebBase::Root)),
        group: RouteGroup::WellKnown,
        allowance: Allowance::Plain,
        shape: shape(
            AuthzPolicy::public(),
            ContextKind::Public,
            limits(RateLimit::unthrottled()),
        ),
        routes: Some(AGENT_CARD_ROUTES),
    },
];
