//! The axum-free route value types: bases, specs, shapes and allowances.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::modules::ApiPaths;

use super::decl::NamedBodyLimit;
use crate::authz::{AuthzPolicy, HandlerVerifier};
use crate::contribute::{ContributionError, HandleId};
use crate::protection::{ContextKind, RateLimit};
use crate::reserved::WEB_ROOT_BASE_PATH;

mod method;
mod validate;
pub use method::RouteMethod;
pub use validate::reserved_prefix_of;
use validate::{route_path_is_valid, validate_extension_base};

/// Where a route set mounts: a closed set of `ApiPaths` constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BasePath {
    Api(ApiBase),
    Web(WebBase),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ApiBase {
    Analytics,
    Content,
    Notifications,
    AdminNotifications,
    AgentRuns,
    Sessions,
    Approvals,
    Agents,
    Slack,
    Teams,
    Marketplace,
    McpRegistry,
    McpExecutions,
    CoreContexts,
    CoreTasks,
    CoreArtifacts,
    Webhook,
    Stream,
    AgentsRegistry,
    Brain,
    AdminBrain,
    Relay,
    Oauth,
    Sso,
    CoreUsers,
    AdminApiKeys,
    Documents,
    Uploads,
    PublicDocumentLinks,
    DocumentFolders,
    Issues,
    InternalLinks,
    Consumer,
    ConsumerDevices,
    Sync,
    GatewayPublic,
    LivePages,
    Mcp,
    AdminServices,
    AdminCli,
    Extension(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WebBase {
    TrackEngagement,
    Root,
}

impl BasePath {
    #[must_use]
    pub const fn path(self) -> &'static str {
        match self {
            Self::Api(api) => match api {
                ApiBase::Analytics => ApiPaths::ANALYTICS_BASE,
                ApiBase::Content => ApiPaths::CONTENT_BASE,
                ApiBase::Notifications => ApiPaths::NOTIFICATIONS,
                ApiBase::AdminNotifications => ApiPaths::ADMIN_NOTIFICATIONS,
                ApiBase::AgentRuns => ApiPaths::AGENT_RUNS,
                ApiBase::Sessions => ApiPaths::SESSIONS,
                ApiBase::Approvals => ApiPaths::APPROVALS,
                ApiBase::Agents => ApiPaths::AGENTS_BASE,
                ApiBase::Slack => ApiPaths::SLACK_BASE,
                ApiBase::Teams => ApiPaths::TEAMS_BASE,
                ApiBase::Marketplace => ApiPaths::MARKETPLACE_BASE,
                ApiBase::McpRegistry => ApiPaths::MCP_REGISTRY,
                ApiBase::McpExecutions => ApiPaths::MCP_EXECUTIONS,
                ApiBase::CoreContexts => ApiPaths::CORE_CONTEXTS,
                ApiBase::CoreTasks => ApiPaths::CORE_TASKS,
                ApiBase::CoreArtifacts => ApiPaths::CORE_ARTIFACTS,
                ApiBase::Webhook => ApiPaths::WEBHOOK,
                ApiBase::Stream => ApiPaths::STREAM_BASE,
                ApiBase::AgentsRegistry => ApiPaths::AGENTS_REGISTRY,
                ApiBase::Brain => ApiPaths::BRAIN,
                ApiBase::AdminBrain => ApiPaths::ADMIN_BRAIN,
                ApiBase::Relay => ApiPaths::RELAY_BASE,
                ApiBase::Oauth => ApiPaths::OAUTH_BASE,
                ApiBase::Sso => ApiPaths::SSO_BASE,
                ApiBase::CoreUsers => ApiPaths::CORE_USERS,
                ApiBase::AdminApiKeys => ApiPaths::ADMIN_API_KEYS,
                ApiBase::Documents => ApiPaths::DOCUMENTS,
                ApiBase::Uploads => ApiPaths::UPLOADS,
                ApiBase::PublicDocumentLinks => ApiPaths::PUBLIC_DOCUMENT_LINKS,
                ApiBase::DocumentFolders => ApiPaths::DOCUMENT_FOLDERS,
                ApiBase::Issues => ApiPaths::ISSUES,
                ApiBase::InternalLinks => ApiPaths::INTERNAL_LINKS,
                ApiBase::Consumer => ApiPaths::CONSUMER_BASE,
                ApiBase::ConsumerDevices => ApiPaths::CONSUMER_DEVICES,
                ApiBase::Sync => ApiPaths::SYNC_BASE,
                ApiBase::GatewayPublic => ApiPaths::GATEWAY_PUBLIC_BASE,
                ApiBase::LivePages => ApiPaths::DOCUMENT_LIVE_PAGES,
                ApiBase::Mcp => ApiPaths::MCP_BASE,
                ApiBase::AdminServices => ApiPaths::ADMIN_SERVICES,
                ApiBase::AdminCli => ApiPaths::ADMIN_CLI,
                ApiBase::Extension(path) => path,
            },
            Self::Web(WebBase::TrackEngagement) => ApiPaths::TRACK_ENGAGEMENT,
            Self::Web(WebBase::Root) => WEB_ROOT_BASE_PATH,
        }
    }

    #[must_use]
    pub const fn is_web_root(self) -> bool {
        matches!(self, Self::Web(WebBase::Root))
    }

    #[must_use]
    pub fn reserved_prefix(
        self,
        reservations: crate::reserved::Reservations,
    ) -> Option<&'static str> {
        reserved_prefix_of(reservations, self.path())
    }

    pub fn validate(self) -> Result<(), ContributionError> {
        match self {
            Self::Api(ApiBase::Extension(path)) => validate_extension_base(path),
            Self::Api(_) | Self::Web(_) => Ok(()),
        }
    }
}

/// What a route set uses beyond a plain, unreserved mount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Allowance {
    Plain,
    ReservedPrefix,
    WebPath,
    BodyLimit,
    UiSession,
    HandlerVerified(HandlerVerifier),
    KernelHandle(HandleId),
    GatewayRoute,
}

/// The request body ceiling a route carries.
///
/// `Default` is the server's 2 MiB limit and `Agent` the agent proxy's
/// privileged limit. `Bytes(n)` is a route's own limit, smaller or larger
/// than the default; the API mount refuses the boot when `n` is zero or above
/// the profile's `server.max_route_body_bytes` ceiling, and enforces it on the
/// declared `Content-Length` and on a streamed body alike. `Named` is read
/// from configuration when the set is mounted and enforced on the extractors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[expect(
    variant_size_differences,
    reason = "a byte count beside a one-byte named limit; boxing a usize would cost more than it saves"
)]
pub enum BodyLimit {
    Default,
    Agent,
    Bytes(usize),
    Named(NamedBodyLimit),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteLimits {
    pub rate: RateLimit,
    pub body: BodyLimit,
}

/// The policy, context and limits one route is mounted behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteSpec {
    pub policy: AuthzPolicy,
    pub context: ContextKind,
    pub limits: RouteLimits,
}

impl RouteSpec {
    #[must_use]
    pub const fn new(policy: AuthzPolicy, context: ContextKind, limits: RouteLimits) -> Self {
        Self {
            policy,
            context,
            limits,
        }
    }

    #[must_use]
    pub fn typed<Req: schemars::JsonSchema, Res: schemars::JsonSchema>(self) -> TypedSpec {
        TypedSpec {
            spec: self,
            openapi: OperationSpec {
                request: schema_of::<Req>,
                response: schema_of::<Res>,
            },
        }
    }

    #[must_use]
    pub const fn shape(self) -> RouteShape {
        RouteShape {
            policy: self.policy,
            context: self.context,
            limits: self.limits,
        }
    }
}

/// The shape a conferral or privileged-shape entry binds a route to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteShape {
    pub policy: AuthzPolicy,
    pub context: ContextKind,
    pub limits: RouteLimits,
}

/// A route spec with the request and response schemas of its operation.
#[derive(Debug, Clone, Copy)]
pub struct TypedSpec {
    pub spec: RouteSpec,
    pub openapi: OperationSpec,
}

#[derive(Debug, Clone, Copy)]
pub struct OperationSpec {
    pub request: fn() -> schemars::Schema,
    pub response: fn() -> schemars::Schema,
}

fn schema_of<T: schemars::JsonSchema>() -> schemars::Schema {
    schemars::schema_for!(T)
}

/// A route path relative to its base, validated when declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RoutePath(&'static str);

impl RoutePath {
    pub fn parse(path: &'static str) -> Result<Self, ContributionError> {
        if route_path_is_valid(path, true) {
            Ok(Self(path))
        } else {
            Err(ContributionError::InvalidPath(path))
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }

    #[must_use]
    pub fn is_service_prefix(self) -> bool {
        self.0 != "/" && !self.0.contains(['{', '}', '*'])
    }
}

/// One declared route: method, path relative to the base, spec and optional
/// operation schemas.
#[derive(Debug, Clone)]
pub struct RouteDef {
    pub method: RouteMethod,
    pub path: RoutePath,
    pub spec: RouteSpec,
    pub openapi: Option<OperationSpec>,
}

impl RouteDef {
    #[must_use]
    pub const fn is_service(&self) -> bool {
        matches!(self.method, RouteMethod::Any)
    }
}
