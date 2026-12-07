//! The `agent_settings` toolset: the one tool by which an agent proposes a
//! change to the settings of the person it runs for.
//!
//! `propose_settings_change` is always held for that person
//! ([`ApprovalService::hold_settings_proposal`]) and changes nothing until the
//! person allows it on `POST /api/v1/approvals/{call_id}/decision`. The held
//! call is listed by `GET /api/v1/approvals` and shown by
//! `GET /api/v1/approvals/{call_id}` with tool `propose_settings_change` on
//! the hosting server, and its recorded arguments are the
//! [`SettingsProposal`](systemprompt_models::sessions::SettingsProposal) the
//! agent sent. A deployment hosts the toolset by listing its id under a
//! hosted server's `toolsets:`; a host without the approval service builds
//! none.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod propose;

use std::time::Duration;

use async_trait::async_trait;
use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Tool};
use systemprompt_extension::mcp::{McpToolHandler, McpToolset, ToolsetCall, execute};
use systemprompt_governance::policy::{ApprovalSettings, GovernanceEngine};
use systemprompt_identifiers::McpServerId;
use systemprompt_mcp_host::HostContext;
use systemprompt_mcp_host::contract::ToolsetSlotBuilder;
use systemprompt_models::sessions::PROPOSE_SETTINGS_CHANGE;
use systemprompt_traits::ConfigWatch;

use crate::approvals::ApprovalService;

pub use propose::{ProposalOutput, ProposalState, ProposeHandler};

pub const TOOLSET_ID: &str = "agent_settings";

pub const INSTRUCTIONS: &str = "Settings proposals. When the person you work for would be better \
served by muting or receiving a kind of notification, or by being asked before every tool call, \
propose it with propose_settings_change and give the reason in a sentence or two. The person \
confirms or declines every proposal; nothing changes until they confirm, and you cannot confirm \
one yourself. Only ask_every_time can be proposed as the approval default.";

/// The settings proposal tool of one hosted MCP server.
#[derive(Debug, Clone)]
pub struct SettingsProposalTools {
    approvals: ApprovalService,
    server_name: McpServerId,
    expiry: Duration,
}

impl SettingsProposalTools {
    #[must_use]
    pub const fn new(
        approvals: ApprovalService,
        server_name: McpServerId,
        expiry: Duration,
    ) -> Self {
        Self {
            approvals,
            server_name,
            expiry,
        }
    }

    #[must_use]
    pub const fn approvals(&self) -> &ApprovalService {
        &self.approvals
    }

    #[must_use]
    pub const fn server_name(&self) -> &McpServerId {
        &self.server_name
    }

    #[must_use]
    pub const fn expiry(&self) -> Duration {
        self.expiry
    }

    #[must_use]
    pub fn list_tools(&self) -> Vec<Tool> {
        vec![ProposeHandler { tools: self }.tool_definition(&self.server_name)]
    }

    pub async fn call(&self, call: ToolsetCall<'_>) -> Result<CallToolResult, McpError> {
        match call.request.name.as_ref() {
            PROPOSE_SETTINGS_CHANGE => {
                execute(
                    call.executor,
                    &ProposeHandler { tools: self },
                    call.request,
                    call.caller,
                    call.client,
                )
                .await
            },
            other => Err(McpError::invalid_params(
                format!("Unknown tool: '{other}'. This server exposes: {PROPOSE_SETTINGS_CHANGE}."),
                None,
            )),
        }
    }
}

#[derive(Debug)]
struct SettingsToolset(SettingsProposalTools);

#[async_trait]
impl McpToolset for SettingsToolset {
    fn id(&self) -> &str {
        TOOLSET_ID
    }

    fn instructions(&self) -> &'static str {
        INSTRUCTIONS
    }

    fn tools(&self) -> Vec<Tool> {
        self.0.list_tools()
    }

    async fn call(&self, call: ToolsetCall<'_>) -> Result<CallToolResult, McpError> {
        self.0.call(call).await
    }
}

fn build(host: &HostContext, server: &McpServerId) -> Option<Box<dyn McpToolset>> {
    let approvals = host.state().find::<ApprovalService>()?;
    let settings = host
        .state()
        .find::<ConfigWatch<GovernanceEngine>>()
        .and_then(|watch| watch.get().approval_settings())
        .unwrap_or_default();
    Some(Box::new(SettingsToolset(SettingsProposalTools::new(
        approvals.clone(),
        server.clone(),
        Duration::from_secs(settings.expiry_seconds),
    ))))
}

pub(crate) fn contribute(slot: &mut ToolsetSlotBuilder) {
    slot.toolset(TOOLSET_ID, |host, server| Ok(build(host, server)));
}

#[must_use]
pub fn default_expiry() -> Duration {
    Duration::from_secs(ApprovalSettings::default().expiry_seconds)
}
