//! Route protection and site-auth configuration value types.
//!
//! A [`RouteProtection`] is everything the host applies around a mounted
//! group: the authorization policy, the context middleware kind, the rate
//! limit and bearer window, the body limit, the closed set of extra
//! protection layers and the frame-options override. The [`RouteGroup`]
//! decides which node roles serve a group.
//!
//! There is no default policy: a protection cannot be built without an
//! [`AuthzPolicy`] and a [`ContextKind`]. The host applies everything it
//! carries through its own enforcement primitives; this module is data only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_manifest::profile::RateLimitsConfig;
use systemprompt_models::auth::UserType;
use systemprompt_provider_contracts::FrameOptions;

use crate::authz::AuthzPolicy;

/// The request-context middleware a route group is mounted behind.
///
/// `HandlerResolved` mounts none and pairs only with a handler-verified
/// policy. `UserUi` is the user context that also admits a person's UI
/// session (the `ui` audience); it is conferred, never plain. Deliberately
/// exhaustive: the host matches every kind, so a new kind cannot reach a
/// wildcard arm and mount with less protection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContextKind {
    Public,
    User,
    UserUi,
    A2a,
    Mcp,
    HandlerResolved,
}

/// The per-second budget a rate limit draws: a named profile rate or a
/// fixed rate.
///
/// `Unthrottled` mounts no limiter: a core member's set may declare it for a
/// route that runs without one, and admission refuses it in an install's set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateBudget {
    OauthPublic,
    OauthAuth,
    Contexts,
    Tasks,
    Artifacts,
    AgentRegistry,
    Agents,
    McpRegistry,
    Mcp,
    Stream,
    Content,
    Notifications,
    Brain,
    Gateway,
    BridgeAuth,
    PerSecond(u64),
    Unthrottled,
}

impl RateBudget {
    #[must_use]
    pub const fn per_second(self, config: &RateLimitsConfig) -> u64 {
        match self {
            Self::OauthPublic => config.oauth_public_per_second,
            Self::OauthAuth => config.oauth_auth_per_second,
            Self::Contexts => config.contexts_per_second,
            Self::Tasks => config.tasks_per_second,
            Self::Artifacts => config.artifacts_per_second,
            Self::AgentRegistry => config.agent_registry_per_second,
            Self::Agents => config.agents_per_second,
            Self::McpRegistry => config.mcp_registry_per_second,
            Self::Mcp => config.mcp_per_second,
            Self::Stream => config.stream_per_second,
            Self::Content => config.content_per_second,
            Self::Notifications => config.notifications_per_second,
            Self::Brain => config.brain_per_second,
            Self::Gateway => config.gateway_per_second,
            Self::BridgeAuth => config.bridge_auth_per_second,
            Self::PerSecond(per_second) => per_second,
            Self::Unthrottled => u64::MAX,
        }
    }
}

/// A rate-limit bucket every route naming it shares, whichever mount places
/// the route.
///
/// The kernel resolves one per-client throttle per scope. A scope belongs to
/// the member holding its anchor base, so only that member's routes name it:
/// a route set of another member, or of an install, is refused at admission
/// and at the kernel re-check. A route that names only the same scope text
/// through [`RateLimit::new`] keeps a throttle of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SharedRateScope {
    Documents,
    ConsumerEvidence,
}

impl SharedRateScope {
    #[must_use]
    pub const fn scope(self) -> &'static str {
        match self {
            Self::Documents => "documents",
            Self::ConsumerEvidence => "consumer_evidence",
        }
    }

    #[must_use]
    pub const fn budget(self) -> RateBudget {
        match self {
            Self::Documents => RateBudget::Content,
            Self::ConsumerEvidence => RateBudget::PerSecond(10),
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Documents => "shared:documents",
            Self::ConsumerEvidence => "shared:consumer_evidence",
        }
    }
}

/// A rate limit charged to a named scope, optionally also charged to the
/// replica-shared window by the signature-verified bearer token.
///
/// `shared_scope` names the [`SharedRateScope`] whose one per-client
/// throttle the route draws on; without it the route's mount builds its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimit {
    pub scope: &'static str,
    pub budget: RateBudget,
    pub bearer_window: bool,
    pub shared_scope: Option<SharedRateScope>,
}

impl RateLimit {
    #[must_use]
    pub const fn new(scope: &'static str, budget: RateBudget) -> Self {
        Self {
            scope,
            budget,
            bearer_window: false,
            shared_scope: None,
        }
    }

    #[must_use]
    pub const fn shared(scope: SharedRateScope) -> Self {
        Self {
            scope: scope.scope(),
            budget: scope.budget(),
            bearer_window: false,
            shared_scope: Some(scope),
        }
    }

    #[must_use]
    pub const fn unthrottled() -> Self {
        Self::new("-", RateBudget::Unthrottled)
    }

    #[must_use]
    pub const fn is_unthrottled(self) -> bool {
        matches!(self.budget, RateBudget::Unthrottled)
    }

    #[must_use]
    pub const fn with_bearer_window(mut self) -> Self {
        self.bearer_window = true;
        self
    }
}

/// The closed set of extra protection layers a route group can carry.
///
/// `SameOriginActorScope` and `RoleHold` read the authenticated request
/// context, so the mount places them inside the user protection that builds
/// it and outside every route's step-up. `ConsumerOrigin` sits innermost,
/// inside the body limit: it refuses a cookie-bearing unsafe request whose
/// `Origin` is not the API's, and marks every response `no-store`. Like
/// every layer, any core member may select it at a base it holds; it is not
/// sealed to `marketplace-http`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProtectionLayer {
    RefuseFileManagedClientWrites,
    SiteAuth,
    SameOriginActorScope,
    RoleHold,
    ConsumerOrigin,
}

impl ProtectionLayer {
    #[must_use]
    pub const fn reads_request_context(self) -> bool {
        matches!(self, Self::SameOriginActorScope | Self::RoleHold)
    }
}

/// A group of routes mounted together; a node's role decides which groups
/// it serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RouteGroup {
    Oauth,
    Agent,
    McpAndStream,
    ContentAndMisc,
    InternalLinks,
    Messaging,
    Extensions,
    Discovery,
    AuthenticatedDiscovery,
    WellKnown,
    Managed,
    Gateway,
    Static,
    Probes,
}

/// Everything the host applies around a router before mounting it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteProtection {
    pub policy: AuthzPolicy,
    pub context: ContextKind,
    pub rate_limit: Option<RateLimit>,
    pub body_limit: Option<usize>,
    pub layers: Vec<ProtectionLayer>,
    pub frame_options: Option<FrameOptions>,
}

impl RouteProtection {
    #[must_use]
    pub const fn new(policy: AuthzPolicy, context: ContextKind) -> Self {
        Self {
            policy,
            context,
            rate_limit: None,
            body_limit: None,
            layers: Vec::new(),
            frame_options: None,
        }
    }

    #[must_use]
    pub const fn with_rate_limit(mut self, rate_limit: RateLimit) -> Self {
        self.rate_limit = Some(rate_limit);
        self
    }

    #[must_use]
    pub const fn with_body_limit(mut self, bytes: usize) -> Self {
        self.body_limit = Some(bytes);
        self
    }

    #[must_use]
    pub fn with_layer(mut self, layer: ProtectionLayer) -> Self {
        if !self.layers.contains(&layer) {
            self.layers.push(layer);
        }
        self
    }

    #[must_use]
    pub const fn with_frame_options(mut self, frame_options: FrameOptions) -> Self {
        self.frame_options = Some(frame_options);
        self
    }

    #[must_use]
    pub fn requires_authentication(&self) -> bool {
        !self.policy.permits(UserType::Anon)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SiteAuthConfig {
    pub login_path: &'static str,
    pub protected_prefixes: &'static [&'static str],
    pub public_prefixes: &'static [&'static str],
    pub required_scope: &'static str,
}
