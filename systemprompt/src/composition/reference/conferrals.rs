//! The sealed conferral rows of the reference composition and the rows that
//! answer its provided-value mount conditions.
//!
//! Each sealed row names the row, its provider and its one holder; beside them
//! stand the core provider of each install conferral the kernel does not issue
//! itself, and the row each provided-value mount condition is answered from.
//!
//! A provider declares its provide under the row name; admission refuses a
//! conferred provide whose row this table does not give that provider, and
//! the kernel reads the table from the admission handoff to record the holder
//! and re-check every read. A host-seeded row's provider is the kernel.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::{
    AGENT_PROXY_ROW, ConditionRow, ConferralName, HELD_CALL_LEDGER_ROW, InstallConferral,
    InstallProvider, KERNEL_OWNER, MCP_PROXY_ROW, OWNER_REASSIGNMENTS_ROW, SERVICES_REFRESH_ROW,
    SIGNING_KEYS_ROW, SealedConferral, TOKEN_AUTHORITY_ROW,
};
use systemprompt_extension::router::ProvidedValue;

use super::core_id::CoreId;

const LIVE_PAGES_ROW: &str = "live-pages";

const CONSUMER_CATALOG_ROW: &str = "consumer-catalog";

const AGENT_CATALOG_ROW: &str = "agent-catalog";

const fn row(name: &'static str, provider: &'static str, holder: CoreId) -> SealedConferral {
    SealedConferral::new(ConferralName::new(name), provider, holder.id())
}

pub(super) const CONFERRALS: &[SealedConferral] = &[
    row("gateway-engines", "gateway", CoreId::GatewayHttp),
    row("gateway-at-rest", "gateway", CoreId::GatewayHttp),
    row("gateway-session-mint", "users", CoreId::GatewayHttp),
    row("gateway-provider-credentials", "ai", CoreId::GatewayHttp),
    SealedConferral::new(TOKEN_AUTHORITY_ROW, KERNEL_OWNER, CoreId::IdentityHttp.id()),
    row("document-link-tokens", "documents", CoreId::FilesHttp),
    SealedConferral::new(SIGNING_KEYS_ROW, KERNEL_OWNER, CoreId::IdentityHttp.id()),
    row("identity-sign-in-sessions", "users", CoreId::IdentityHttp),
    row("identity-oauth-repositories", "oauth", CoreId::IdentityHttp),
    row("gateway-manifest-signer", "gateway", CoreId::GatewayHttp),
    row("bridge-release-source", "gateway", CoreId::GatewayHttp),
    row("gateway-settings", "gateway", CoreId::GatewayHttp),
    row("bridge-event-stream", "gateway", CoreId::GatewayHttp),
    row("drive-tokens", "documents", CoreId::FilesHttp),
    SealedConferral::new(
        OWNER_REASSIGNMENTS_ROW,
        KERNEL_OWNER,
        CoreId::IdentityHttp.id(),
    ),
    row("identity-plugin-tokens", "oauth", CoreId::IdentityHttp),
    row("agent-secret-presence", "agent", CoreId::AgentHttp),
    SealedConferral::new(HELD_CALL_LEDGER_ROW, "agent_runs", KERNEL_OWNER),
    row("drive-held-writes", "agent_runs", CoreId::FilesHttp),
    row(
        CONSUMER_CATALOG_ROW,
        CoreId::GatewayHttp.id(),
        CoreId::MarketplaceHttp,
    ),
    row(
        AGENT_CATALOG_ROW,
        CoreId::GatewayHttp.id(),
        CoreId::AgentRunsApi,
    ),
    row(LIVE_PAGES_ROW, CoreId::Documents.id(), CoreId::FilesHttp),
    SealedConferral::new(SERVICES_REFRESH_ROW, KERNEL_OWNER, CoreId::Scheduler.id()),
    SealedConferral::new(AGENT_PROXY_ROW, KERNEL_OWNER, CoreId::AgentHttp.id()),
    SealedConferral::new(MCP_PROXY_ROW, KERNEL_OWNER, CoreId::McpHttp.id()),
];

pub(super) const CONDITION_ROWS: &[ConditionRow] = &[
    ConditionRow::new(ProvidedValue::LivePages, ConferralName::new(LIVE_PAGES_ROW)),
    ConditionRow::new(
        ProvidedValue::ConsumerCatalog,
        ConferralName::new(CONSUMER_CATALOG_ROW),
    ),
];

pub(super) const INSTALL_PROVIDERS: &[InstallProvider] = &[
    InstallProvider {
        row: InstallConferral::GitSourceSync,
        provider: "managed_resources",
    },
    InstallProvider {
        row: InstallConferral::AdmittedModels,
        provider: CoreId::GatewayHttp.id(),
    },
    InstallProvider {
        row: InstallConferral::AgentInvocations,
        provider: CoreId::AgentHttp.id(),
    },
    InstallProvider {
        row: InstallConferral::DocumentGrants,
        provider: "documents",
    },
    InstallProvider {
        row: InstallConferral::DocumentFolderIds,
        provider: "files",
    },
];
