//! The closed vocabulary of core members that hold reservation rows: each
//! id the composition writes paths, shapes, CLI paths and conferrals for.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CoreId {
    ContentHttp,
    AnalyticsHttp,
    NotificationsHttp,
    AgentRunsApi,
    Slack,
    Teams,
    Cloud,
    MarketplaceHttp,
    FilesHttp,
    Documents,
    McpHttp,
    AgentHttp,
    BrainHttp,
    GatewayHttp,
    IdentityHttp,
    Issues,
    RelayHttp,
    Scheduler,
}

impl CoreId {
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::ContentHttp => "content-http",
            Self::AnalyticsHttp => "analytics-http",
            Self::NotificationsHttp => "notifications-http",
            Self::AgentRunsApi => "agent_runs_api",
            Self::Slack => "slack",
            Self::Teams => "teams",
            Self::Cloud => "cloud",
            Self::MarketplaceHttp => "marketplace-http",
            Self::FilesHttp => "files-http",
            Self::Documents => "documents",
            Self::McpHttp => "mcp-http",
            Self::AgentHttp => "agent-http",
            Self::BrainHttp => "brain-http",
            Self::GatewayHttp => "gateway-http",
            Self::IdentityHttp => "identity-http",
            Self::Issues => "issues",
            Self::RelayHttp => "relay-http",
            Self::Scheduler => "scheduler",
        }
    }
}
