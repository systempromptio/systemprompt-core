//! Whether a held call may be allowed: the decision policy's refusal of an
//! allow, and whether a session grant for the tool still stands. With no
//! governance engine every allow is refused, since none can be checked.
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
//! allow that names no hash is refused the same way whenever the held call
//! carries one, so a client cannot skip the check; a deny needs none.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::policy::ApprovalRequest;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::sessions::{ExecutionMode, WidenPolicyRequest};

use super::ApprovalService;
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
        None if !request.args_digest.is_empty() => {
            Err(SessionsError::ApprovalInputChanged(request.call_id.clone()))
        },
        Some(_) | None => Ok(()),
    }
}

pub(super) fn allowed_once_only(
    session: &SessionRow,
    request: &ApprovalRequest,
) -> SessionsResult<bool> {
    Ok(summary_of(session)?.mode == ExecutionMode::Remote && is_widening(request))
}

impl ApprovalService {
    pub(super) fn refusal(
        &self,
        request: &ApprovalRequest,
        owner: &UserId,
        roles: &[String],
    ) -> Option<PolicyRefusal> {
        let Some(policy) = &self.policy else {
            tracing::warn!(
                call_id = %request.call_id,
                tool = %request.tool_name,
                "no governance engine is configured; an allow of the held call is refused"
            );
            return Some(PolicyRefusal::Unchecked);
        };
        policy
            .denial(request, owner, roles)
            .map(|reason| PolicyRefusal::Denied { reason })
    }

    pub async fn granted(
        &self,
        context_id: &ContextId,
        owner: &UserId,
        request: &ApprovalRequest,
    ) -> SessionsResult<bool> {
        if is_widening(request) {
            return Ok(false);
        }
        if !self
            .sessions
            .tool_granted(context_id, request.tool_name.as_str())
            .await?
        {
            return Ok(false);
        }
        let owner_roles = self
            .users
            .find_by_id(owner)
            .await
            .map_err(SessionsError::Decider)?
            .map(|user| user.roles)
            .unwrap_or_default();
        Ok(self.refusal(request, owner, &owner_roles).is_none())
    }
}
