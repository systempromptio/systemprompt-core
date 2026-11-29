//! Whether a held call is already allowed for its session: a session grant
//! for the tool that governance's decision policy still permits the owner.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::policy::ApprovalRequest;
use systemprompt_identifiers::{ContextId, UserId};

use super::ApprovalService;
use crate::sessions::{SessionsError, SessionsResult};

impl ApprovalService {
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
        let Some(policy) = &self.policy else {
            return Ok(true);
        };
        let owner_roles = self
            .users
            .find_by_id(owner)
            .await
            .map_err(SessionsError::Decider)?
            .map(|user| user.roles)
            .unwrap_or_default();
        Ok(policy.denial(request, owner, &owner_roles).is_none())
    }
}
