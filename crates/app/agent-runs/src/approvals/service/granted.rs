//! Whether a held call may be allowed: the decision policy's refusal of an
//! allow, and whether a session grant for the tool still stands. With no
//! governance engine every allow is refused, since none can be checked.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::policy::ApprovalRequest;
use systemprompt_identifiers::{ContextId, UserId};

use super::ApprovalService;
use crate::sessions::{PolicyRefusal, SessionsError, SessionsResult};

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
