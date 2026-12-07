//! The `propose_settings_change` handler: validates the proposal, holds it for
//! the signed-in person and answers the held call's id. It applies nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::ErrorData as McpError;
use schemars::JsonSchema;
use serde::Serialize;
use systemprompt_extension::mcp::{McpOutputSchema, McpToolHandler};
use systemprompt_identifiers::{CallId, McpExecutionId};
use systemprompt_models::execution::context::RequestContext;
use systemprompt_models::sessions::{PROPOSE_SETTINGS_CHANGE, SettingsProposal};
use systemprompt_traits::HoldOutcome;

use super::SettingsProposalTools;
use crate::approvals::{ProposalHold, ProposalHoldError};

/// Where a proposal stands after the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProposalState {
    Held,
    AlreadyConfirmed,
}

/// The answer of `propose_settings_change`.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ProposalOutput {
    pub call_id: CallId,
    pub state: ProposalState,
    pub expires_in_seconds: u64,
}

impl McpOutputSchema for ProposalOutput {
    fn artifact_type() -> &'static str {
        PROPOSE_SETTINGS_CHANGE
    }

    fn terse_wire(&self) -> bool {
        true
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ProposeHandler<'a> {
    pub tools: &'a SettingsProposalTools,
}

fn refused(error: ProposalHoldError) -> McpError {
    match error {
        ProposalHoldError::Refused(refusal) => McpError::invalid_params(refusal.to_string(), None),
        other => {
            tracing::error!(error = %other, "a settings proposal could not be held");
            McpError::internal_error("the proposal could not be held; try the call again", None)
        },
    }
}

impl McpToolHandler for ProposeHandler<'_> {
    type Input = SettingsProposal;
    type Output = ProposalOutput;

    fn tool_name(&self) -> &'static str {
        PROPOSE_SETTINGS_CHANGE
    }

    fn description(&self) -> &'static str {
        "Propose a change to the settings of the person you work for: notification kinds to switch \
         on or off, or asking before every tool call (approval_default: ask_every_time). The person \
         confirms or declines; nothing changes until they confirm."
    }

    async fn handle(
        &self,
        input: SettingsProposal,
        ctx: &RequestContext,
        _exec_id: &McpExecutionId,
    ) -> Result<(ProposalOutput, String), McpError> {
        let Some(user) = ctx.user.as_ref() else {
            return Err(McpError::invalid_request(
                "a settings proposal is made for the signed-in person; this call carried none",
                None,
            ));
        };
        let hold = ProposalHold {
            owner: &user.id,
            server: self.tools.server_name(),
            proposal: &input,
            expiry: self.tools.expiry(),
        };
        let outcome = self
            .tools
            .approvals()
            .hold_settings_proposal(&hold)
            .await
            .map_err(refused)?;
        let (call_id, state) = match outcome {
            HoldOutcome::Pending(call_id) => (call_id, ProposalState::Held),
            HoldOutcome::Admitted(call_id) => (call_id, ProposalState::AlreadyConfirmed),
            HoldOutcome::Refused(refusal) => {
                return Err(McpError::invalid_request(
                    format!("the proposal was not held: {}", refusal.reason()),
                    None,
                ));
            },
        };
        let summary = match state {
            ProposalState::Held => {
                format!("proposal {call_id} is waiting for the person to confirm")
            },
            ProposalState::AlreadyConfirmed => format!("proposal {call_id} was already confirmed"),
        };
        Ok((
            ProposalOutput {
                call_id,
                state,
                expires_in_seconds: self.tools.expiry().as_secs(),
            },
            summary,
        ))
    }
}
