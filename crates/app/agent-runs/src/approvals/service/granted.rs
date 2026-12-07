//! Whether a held call may be allowed: the decision policy's refusal of an
//! allow, and whether a session grant for the call still stands.
//!
//! Both belong to the [`ApprovalDecider`], so nothing answers a held call from
//! a grant without the governance chain to check it against.
//!
//! A held call for a managed MCP server's tool ([`HeldTarget`]) is answered
//! only by a grant for that exact server and tool, matched as two fields
//! (the ledger's standing grant), never by its governed name; any other held
//! call by a grant for its tool name, which no held call with a target ever
//! writes.
//!
//! A remote role's Drive write ([`DriveWrite::is_engine_write`]) is allowed
//! once only: its owner decides each write, so it is never answered from a
//! session grant and an allow for the session given to one is refused
//! (`SessionAllow::Refused`) with nothing recorded.
//!
//! A settings proposal (`propose_settings_change`) is never answered from a
//! session grant either, and an allow for the session given to one is
//! recorded as a single allow: each proposal is confirmed on its own.
//!
//! A call the proxy held only because its owner asks every time
//! ([`ASK_EVERY_TIME_RULE`]) is never answered from a session grant either,
//! and an allow for the session given to one is recorded as a single allow.
//!
//! A request to widen the sandbox policy (its input is a
//! [`WidenPolicyRequest`]) is never answered from a session grant: a grant
//! names a tool, and the tool a widening names is the one the sandbox denied,
//! so a grant would allow every later widening that tool raises. In a
//! `Remote` session a widening is asked every time, and an allow for the
//! session given to one is recorded as a single allow.
//!
//! An allow that names the hash of the input its decider saw is refused when
//! that hash is not the held call's: the decider allowed other input. An
//! allow that names no hash is recorded against the held input: the row's
//! arguments and digest are never rewritten after it is opened, and a spend
//! compares the digest exactly, so the allow admits only the input that was
//! held. A deny needs no hash.
//!
//! A session grant for a managed MCP target stands only while its allow's
//! seal verifies (the ledger's standing check).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::policy::ApprovalRequest;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::sessions::{DriveWrite, ExecutionMode, HeldTarget, WidenPolicyRequest};
use systemprompt_traits::ASK_EVERY_TIME_RULE;

use super::ApprovalDecider;
use super::proposal::is_settings_proposal;
use crate::approvals::repository::{HeldCallRow, HeldCallScope};
use crate::sessions::service::summary_of;
use crate::sessions::{PolicyRefusal, SessionRow, SessionsError, SessionsResult};

pub(super) fn is_widening(request: &ApprovalRequest) -> bool {
    serde_json::from_value::<WidenPolicyRequest>(request.arguments.clone()).is_ok()
}

pub(super) fn unseen_input(request: &ApprovalRequest, seen: Option<&str>) -> SessionsResult<()> {
    match seen {
        Some(hash) if hash != request.args_digest => {
            Err(SessionsError::ApprovalInputChanged(request.call_id.clone()))
        },
        Some(_) | None => Ok(()),
    }
}

pub(super) fn held_target(held: &HeldCallRow) -> Option<HeldTarget> {
    match (&held.mcp_server, &held.mcp_tool) {
        (Some(server), Some(tool)) => Some(HeldTarget {
            server: server.clone(),
            tool: tool.clone(),
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SessionAllow {
    Granted,
    Once,
    Refused,
}

pub(super) fn session_allow(
    session: Option<&SessionRow>,
    request: &ApprovalRequest,
    target: Option<&HeldTarget>,
) -> SessionsResult<SessionAllow> {
    if request.rule == ASK_EVERY_TIME_RULE {
        return Ok(SessionAllow::Once);
    }
    if target.is_some_and(DriveWrite::is_engine_write) {
        return Ok(SessionAllow::Refused);
    }
    if is_settings_proposal(request, target) {
        return Ok(SessionAllow::Once);
    }
    let Some(session) = session else {
        return Ok(SessionAllow::Once);
    };
    Ok(
        if summary_of(session)?.mode == ExecutionMode::Remote && is_widening(request) {
            SessionAllow::Once
        } else {
            SessionAllow::Granted
        },
    )
}

impl ApprovalDecider {
    pub(super) fn refusal(
        &self,
        request: &ApprovalRequest,
        owner: &UserId,
        roles: &[String],
    ) -> Option<PolicyRefusal> {
        self.policy()
            .denial(request, owner, roles)
            .map(|reason| PolicyRefusal::Denied { reason })
    }

    pub async fn granted(
        &self,
        context_id: &ContextId,
        owner: &UserId,
        request: &ApprovalRequest,
        target: Option<&HeldTarget>,
    ) -> SessionsResult<bool> {
        if is_widening(request)
            || target.is_some_and(DriveWrite::is_engine_write)
            || is_settings_proposal(request, target)
        {
            return Ok(false);
        }
        let standing = match target {
            Some(target) => {
                self.approvals()
                    .has_standing(&HeldCallScope {
                        context_id,
                        owner,
                        server: &target.server,
                        tool: &target.tool,
                    })
                    .await?
            },
            None => {
                self.approvals()
                    .sessions
                    .tool_granted(context_id, request.tool_name.as_str())
                    .await?
            },
        };
        if !standing {
            return Ok(false);
        }
        let owner_roles = self
            .approvals()
            .users
            .find_by_id(owner)
            .await
            .map_err(SessionsError::Decider)?
            .map(|user| user.roles)
            .unwrap_or_default();
        Ok(self.refusal(request, owner, &owner_roles).is_none())
    }
}
