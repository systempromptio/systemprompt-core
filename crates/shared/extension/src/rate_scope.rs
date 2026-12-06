//! The rate-limit buckets several routes share, whichever mount places them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::protection::RateBudget;

/// A rate-limit bucket every route naming it shares, whichever mount places
/// the route.
///
/// The kernel resolves one per-client throttle per scope. A scope belongs to
/// the members its anchor names (`router::shared_scope_anchor`): the holder
/// of the documents or consumer base, the holder of the API-key, admin CLI or
/// admin services base at that base for `Admin`, and, for each gateway scope,
/// the core holder of the built-in gateway prefix covering a def at the
/// own-prefixes claim when that prefix is one of the scope's own (the bridge
/// credential exchange, the bridge release routes, or the remaining traffic
/// and Drive prefixes), and the holder of the agents or MCP base for the two
/// proxy scopes. A route set of any other member, or of an install, is
/// refused at admission and at the kernel re-check. A route that names only the
/// same scope text through [`RateLimit::new`](crate::RateLimit::new) keeps a
/// throttle of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SharedRateScope {
    Documents,
    ConsumerEvidence,
    GatewayTraffic,
    BridgeAuth,
    BridgeRelease,
    Admin,
    AgentProxy,
    McpProxy,
}

impl SharedRateScope {
    #[must_use]
    pub const fn scope(self) -> &'static str {
        match self {
            Self::Documents => "documents",
            Self::ConsumerEvidence => "consumer_evidence",
            Self::GatewayTraffic => "gateway",
            Self::BridgeAuth => "bridge_auth",
            Self::BridgeRelease => "bridge_release",
            Self::Admin => "admin",
            Self::AgentProxy => "agents",
            Self::McpProxy => "mcp",
        }
    }

    #[must_use]
    pub const fn budget(self) -> RateBudget {
        match self {
            Self::Documents => RateBudget::Content,
            Self::ConsumerEvidence | Self::Admin => RateBudget::PerSecond(10),
            Self::GatewayTraffic => RateBudget::Gateway,
            Self::BridgeAuth => RateBudget::BridgeAuth,
            Self::BridgeRelease => RateBudget::PerSecond(5),
            Self::AgentProxy => RateBudget::Agents,
            Self::McpProxy => RateBudget::Mcp,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Documents => "shared:documents",
            Self::ConsumerEvidence => "shared:consumer_evidence",
            Self::GatewayTraffic => "shared:gateway",
            Self::BridgeAuth => "shared:bridge_auth",
            Self::BridgeRelease => "shared:bridge_release",
            Self::Admin => "shared:admin",
            Self::AgentProxy => "shared:agents",
            Self::McpProxy => "shared:mcp",
        }
    }
}
