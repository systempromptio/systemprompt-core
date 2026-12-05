//! The privileged route shapes core members hold, in the order of the
//! reference composition; the Slack and Teams shapes exist only with their
//! features.
//!
//! The kernel's own shape (the agent proxy's body limit) is the extension
//! crate's.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::{Method, PrivilegedShape, RoutePin};
use systemprompt_extension::router::{
    Allowance, ApiBase, BasePath, BaseRef, GatewayPath, RouteLimits, RouteShape, WebBase,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandleId, HandlerVerifier, RateBudget, RateLimit, RouteGroup,
};
use systemprompt_models::auth::UserType;
use systemprompt_models::modules::ApiPaths;

use super::core_id::CoreId;
use super::parts::{limits, shape};

const CONTENT_LIMITS: RouteLimits = limits(RateLimit::new("content", RateBudget::Content));
const NOTIFICATIONS_LIMITS: RouteLimits =
    limits(RateLimit::new("notifications", RateBudget::Notifications));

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

const CONTENT_PUBLIC: RouteShape =
    shape(AuthzPolicy::public(), ContextKind::Public, CONTENT_LIMITS);
const CONTENT_USER: RouteShape = shape(AuthzPolicy::user(), ContextKind::User, CONTENT_LIMITS);
const CONTENT_ADMIN: RouteShape = shape(AuthzPolicy::admin(), ContextKind::User, CONTENT_LIMITS);

pub(crate) const CONTENT_GENERATE_ROUTES: &[RoutePin] = &[(Method::POST, "/links/generate")];
pub(crate) const CONTENT_LINK_ANALYTICS_ROUTES: &[RoutePin] = &[
    (Method::GET, "/links"),
    (Method::GET, "/links/{link_id}/performance"),
    (Method::GET, "/links/{link_id}/clicks"),
    (Method::GET, "/links/campaigns/{campaign_id}/performance"),
    (Method::GET, "/links/journey"),
];
pub(crate) const CONTENT_REDIRECT_ROUTES: &[RoutePin] = &[(Method::GET, "/r/{short_code}")];
pub(crate) const MCP_REGISTRY_ROUTES: &[RoutePin] = &[(Method::GET, "/")];
pub(crate) const AGENT_REGISTRY_ROUTES: &[RoutePin] = &[(Method::GET, "/")];
pub(crate) const AGENT_CARD_ROUTES: &[RoutePin] = &[
    (Method::GET, ApiPaths::WELLKNOWN_AGENT_CARD),
    (Method::GET, ApiPaths::WELLKNOWN_AGENT_CARDS),
    (Method::GET, ApiPaths::WELLKNOWN_AGENT_CARD_ROUTE),
];

const BRAIN_LIMITS: RouteLimits = limits(RateLimit::new("brain", RateBudget::Brain));

pub(super) const ALWAYS: [PrivilegedShape; 27] = [
    PrivilegedShape {
        owner: CoreId::ContentHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Content)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: CONTENT_PUBLIC,
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::ContentHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Content)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: CONTENT_USER,
        routes: Some(CONTENT_GENERATE_ROUTES),
    },
    PrivilegedShape {
        owner: CoreId::ContentHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Content)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: CONTENT_ADMIN,
        routes: Some(CONTENT_LINK_ANALYTICS_ROUTES),
    },
    PrivilegedShape {
        owner: CoreId::ContentHttp.id(),
        base: BaseRef::Path(BasePath::Web(WebBase::Root)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::Plain,
        shape: CONTENT_PUBLIC,
        routes: Some(CONTENT_REDIRECT_ROUTES),
    },
    PrivilegedShape {
        owner: CoreId::AnalyticsHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Analytics)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: CONTENT_ADMIN,
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::AnalyticsHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Analytics)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::KernelHandle(HandleId::AnalyticsBroadcaster),
        shape: CONTENT_ADMIN,
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::AnalyticsHttp.id(),
        base: BaseRef::Path(BasePath::Web(WebBase::TrackEngagement)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::WebPath,
        shape: CONTENT_PUBLIC,
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::NotificationsHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Notifications)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::Plain,
        shape: shape(AuthzPolicy::user(), ContextKind::User, NOTIFICATIONS_LIMITS),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::NotificationsHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::AdminNotifications)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::admin(),
            ContextKind::User,
            NOTIFICATIONS_LIMITS,
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::NotificationsHttp.id(),
        base: BaseRef::Gateway(GatewayPath::BridgeNotifications),
        group: RouteGroup::Gateway,
        allowance: Allowance::GatewayRoute,
        shape: shape(
            AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential),
            ContextKind::HandlerResolved,
            limits(
                RateLimit::new("bridge_notifications", RateBudget::Notifications)
                    .with_bearer_window(),
            ),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::AgentRunsApi.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::AgentRuns)),
        group: RouteGroup::Agent,
        allowance: Allowance::Plain,
        shape: shape(
            AuthzPolicy::user(),
            ContextKind::User,
            limits(RateLimit::new("agent_runs", RateBudget::Tasks)),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::AgentRunsApi.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Sessions)),
        group: RouteGroup::Agent,
        allowance: Allowance::Plain,
        shape: shape(
            AuthzPolicy::user(),
            ContextKind::User,
            limits(RateLimit::new("agent_runs", RateBudget::Tasks)),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::AgentRunsApi.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Approvals)),
        group: RouteGroup::Agent,
        allowance: Allowance::Plain,
        shape: shape(
            AuthzPolicy::user(),
            ContextKind::User,
            limits(RateLimit::new("agent_runs", RateBudget::Tasks)),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::AgentRunsApi.id(),
        base: BaseRef::Gateway(GatewayPath::BridgeSessions),
        group: RouteGroup::Gateway,
        allowance: Allowance::GatewayRoute,
        shape: shape(
            AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential),
            ContextKind::HandlerResolved,
            limits(RateLimit::new("bridge_sessions", RateBudget::Tasks).with_bearer_window()),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::McpHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::McpRegistry)),
        group: RouteGroup::McpAndStream,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::public(),
            ContextKind::Public,
            limits(RateLimit::new("mcp_registry", RateBudget::McpRegistry)),
        ),
        routes: Some(MCP_REGISTRY_ROUTES),
    },
    PrivilegedShape {
        owner: CoreId::McpHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::McpExecutions)),
        group: RouteGroup::McpAndStream,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::authenticated(),
            ContextKind::User,
            limits(RateLimit::new("mcp", RateBudget::Mcp)),
        ),
        routes: None,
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
    PrivilegedShape {
        owner: CoreId::Cloud.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Sync)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::restricted_to(&[UserType::Service]),
            ContextKind::User,
            limits(RateLimit::unthrottled()),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::MarketplaceHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Marketplace)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::public(),
            ContextKind::Public,
            limits(RateLimit::new("marketplace", RateBudget::Content)),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::BrainHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Brain)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: shape(AuthzPolicy::user(), ContextKind::User, BRAIN_LIMITS),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::BrainHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::AdminBrain)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: shape(AuthzPolicy::admin(), ContextKind::User, BRAIN_LIMITS),
        routes: None,
    },
];
