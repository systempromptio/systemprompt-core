//! [`DecisionPolicy`]: governance asked again when a person allows a held
//! call.
//!
//! A held call reaches a person because something asked: the
//! `require_approval` policy, or a remote role that says its own rules ask.
//! A role is not trusted to have run its deny rules first, so a person's
//! `Allow` or `AllowForSession` is checked against the instance's own
//! governance chain for the call's tool, its arguments and the owner before
//! it is recorded; a call the chain denies cannot be allowed by anyone. A
//! `Deny` needs no check. The chain is evaluated, not charged: a decision
//! is not another call, so every rate window reads as uncharged
//! ([`GovernanceEngine::uncharged`]). The role's call is counted once, when
//! the MCP proxy evaluates the `tools/call` it sends.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::authz::types::Decision;
use systemprompt_governance::policy::{
    AccessScope, AgentScope, ApprovalRequest, GovernanceEngine, GovernedInput, GovernedTarget,
    PolicyContext,
};
use systemprompt_identifiers::{SessionId, UserId};
use systemprompt_provider_contracts::governance::McpToolInput;
use systemprompt_traits::ConfigWatch;

/// The instance's governance chain, as the decision re-check reads it.
#[derive(Debug, Clone)]
pub struct DecisionPolicy {
    governance: ConfigWatch<GovernanceEngine>,
}

impl DecisionPolicy {
    #[must_use]
    pub const fn new(governance: ConfigWatch<GovernanceEngine>) -> Self {
        Self { governance }
    }

    #[must_use]
    pub fn denial(
        &self,
        request: &ApprovalRequest,
        owner: &UserId,
        roles: &[String],
    ) -> Option<String> {
        let engine = self.governance.get();
        let input = GovernedInput::tool_arguments(McpToolInput::new(request.arguments.clone()));
        let session_id = request.session_id.clone().unwrap_or_else(SessionId::system);
        let counts = engine.uncharged();
        let context = PolicyContext {
            target: GovernedTarget::Tool {
                tool: request.tool_name.clone(),
            },
            agent_scope: AgentScope::User {
                user_id: owner.clone(),
            },
            access_scope: AccessScope::from_roles(roles),
            roles,
            session_id: &session_id,
            user_id: owner,
            input: &input,
            call_id: &request.call_id,
            rate_counts: &counts,
        };
        match engine.evaluate(&context).decision {
            Decision::Deny { reason } => Some(reason.to_string()),
            _ => None,
        }
    }
}
