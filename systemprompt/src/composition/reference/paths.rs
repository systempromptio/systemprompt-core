//! The reserved paths every core member holds, in every build whether or not
//! the member is linked, composed or enabled.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::{KERNEL_PATHS, ReservedPath, nested_rows_are_bounded};
use systemprompt_models::modules::ApiPaths;

use super::core_id::CoreId;

const fn prefix(owner: CoreId, path: &'static str) -> ReservedPath {
    ReservedPath::prefix(owner.id(), path)
}

const fn subtree(owner: CoreId, path: &'static str) -> ReservedPath {
    ReservedPath::subtree(owner.id(), path)
}

const fn exact(owner: CoreId, path: &'static str) -> ReservedPath {
    ReservedPath::exact(owner.id(), path)
}

pub(super) const MEMBER_PATHS: &[ReservedPath] = &[
    prefix(CoreId::ContentHttp, ApiPaths::CONTENT_BASE),
    subtree(CoreId::ContentHttp, ApiPaths::CONTENT_REDIRECT_BASE),
    prefix(CoreId::AnalyticsHttp, ApiPaths::ANALYTICS_BASE),
    subtree(CoreId::AnalyticsHttp, ApiPaths::TRACK_BASE),
    prefix(CoreId::NotificationsHttp, ApiPaths::NOTIFICATIONS),
    subtree(CoreId::NotificationsHttp, ApiPaths::ADMIN_NOTIFICATIONS),
    prefix(CoreId::AgentRunsApi, ApiPaths::AGENT_RUNS),
    prefix(CoreId::AgentRunsApi, ApiPaths::SESSIONS),
    prefix(CoreId::AgentRunsApi, ApiPaths::APPROVALS),
    prefix(CoreId::Slack, ApiPaths::SLACK_BASE),
    prefix(CoreId::Teams, ApiPaths::TEAMS_BASE),
    prefix(CoreId::Cloud, ApiPaths::CLOUD_TENANTS),
    prefix(CoreId::McpHttp, ApiPaths::MCP_BASE),
    exact(CoreId::McpHttp, ApiPaths::MCP_REGISTRY),
    subtree(CoreId::McpHttp, ApiPaths::MCP_EXECUTIONS),
    subtree(CoreId::AgentHttp, ApiPaths::CORE_CONTEXTS),
    subtree(CoreId::AgentHttp, ApiPaths::CORE_TASKS),
    subtree(CoreId::AgentHttp, ApiPaths::CORE_ARTIFACTS),
    prefix(CoreId::AgentHttp, ApiPaths::AGENTS_BASE),
    exact(CoreId::AgentHttp, ApiPaths::AGENTS_REGISTRY),
    prefix(CoreId::AgentHttp, ApiPaths::WEBHOOK),
    prefix(CoreId::AgentHttp, ApiPaths::STREAM_BASE),
    exact(CoreId::AgentHttp, ApiPaths::WELLKNOWN_AGENT_CARD),
    subtree(CoreId::AgentHttp, ApiPaths::WELLKNOWN_AGENT_CARDS),
    prefix(CoreId::MarketplaceHttp, ApiPaths::MARKETPLACE_BASE),
    prefix(CoreId::BrainHttp, ApiPaths::BRAIN),
    subtree(CoreId::BrainHttp, ApiPaths::ADMIN_BRAIN),
    prefix(CoreId::RelayHttp, ApiPaths::RELAY_BASE),
    subtree(CoreId::IdentityHttp, ApiPaths::OAUTH_BASE),
    subtree(CoreId::IdentityHttp, ApiPaths::SSO_BASE),
    subtree(CoreId::IdentityHttp, ApiPaths::CORE_USERS),
    subtree(CoreId::IdentityHttp, ApiPaths::ADMIN_API_KEYS),
    exact(CoreId::IdentityHttp, ApiPaths::AUTH_LINK_PASSKEY),
    exact(CoreId::IdentityHttp, ApiPaths::WELLKNOWN_JWKS),
    exact(
        CoreId::IdentityHttp,
        ApiPaths::WELLKNOWN_APPLE_APP_SITE_ASSOCIATION,
    ),
    exact(CoreId::IdentityHttp, ApiPaths::WELLKNOWN_ASSETLINKS),
    subtree(CoreId::IdentityHttp, ApiPaths::WELLKNOWN_OAUTH_SERVER),
    subtree(CoreId::IdentityHttp, ApiPaths::WELLKNOWN_OPENID_CONFIG),
    subtree(CoreId::IdentityHttp, ApiPaths::WELLKNOWN_OAUTH_PROTECTED),
    exact(CoreId::GatewayHttp, ApiPaths::WELLKNOWN_BRIDGE),
    exact(CoreId::Scheduler, ApiPaths::ADMIN_CLI),
    subtree(CoreId::Scheduler, ApiPaths::ADMIN_SERVICES),
    prefix(CoreId::FilesHttp, ApiPaths::DOCUMENTS),
    prefix(CoreId::FilesHttp, ApiPaths::DOCUMENT_FOLDERS),
    prefix(CoreId::FilesHttp, ApiPaths::UPLOADS),
    prefix(CoreId::FilesHttp, ApiPaths::ISSUES),
    subtree(CoreId::Documents, ApiPaths::INTERNAL_LINKS),
    prefix(CoreId::Cloud, ApiPaths::SYNC_BASE),
    prefix(CoreId::MarketplaceHttp, ApiPaths::CONSUMER_BASE),
    prefix(CoreId::GatewayHttp, ApiPaths::GATEWAY_PUBLIC_BASE),
    subtree(CoreId::FilesHttp, ApiPaths::PUBLIC_DOCUMENT_LINKS),
];

const PATH_COUNT: usize = KERNEL_PATHS.len() + MEMBER_PATHS.len();

const fn joined() -> [ReservedPath; PATH_COUNT] {
    let mut out = [KERNEL_PATHS[0]; PATH_COUNT];
    let mut at = 0;
    while at < KERNEL_PATHS.len() {
        out[at] = KERNEL_PATHS[at];
        at += 1;
    }
    let mut member = 0;
    while member < MEMBER_PATHS.len() {
        out[at] = MEMBER_PATHS[member];
        at += 1;
        member += 1;
    }
    out
}

const _: () = assert!(
    nested_rows_are_bounded(&joined()),
    "a row nested under another owner's row must be Exact or Subtree, never Prefix"
);
