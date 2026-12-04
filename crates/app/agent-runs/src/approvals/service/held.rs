//! Admitting a remote role's `tools/call` against its held calls: the
//! single spend of an allow, or the session's standing grant.
//!
//! The claim's session is the one named by the role's credential, so it must
//! exist and belong to the claim's owner. A held call names the tool as the
//! role's engine offered it (`server_tool`, see [`engine_tool_name`]) and
//! the digest of the input the owner was shown ([`args_digest`], the digest
//! the decision is bound to). A call that names a held call spends its allow
//! once; one whose held call is still pending, or that names none, is
//! admitted only by a standing grant for the tool in that session. A
//! standing grant is not spent: it admits the tool until the session ends
//! (its `expires_at`), each call still evaluated by the governance chain.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::protocol::names::mcp_server_slug;
use systemprompt_engine::mcp::qualify;
use systemprompt_governance::policy::{ApprovalStatus, args_digest};
use systemprompt_identifiers::{ContextId, McpToolName, ServiceName};
use systemprompt_traits::{HeldCallAdmission, HeldCallClaim, HeldCallRefusal};

use super::ApprovalService;
use crate::approvals::repository::{HeldCallRow, HeldCallSpend};
use crate::sessions::SessionsResult;

#[must_use]
pub fn engine_tool_name(server: &ServiceName, tool: &McpToolName) -> McpToolName {
    McpToolName::new(qualify(&mcp_server_slug(server.as_str()), tool.as_str()))
}

fn mismatch(
    held: &HeldCallRow,
    claim: &HeldCallClaim<'_>,
    tool: &McpToolName,
    digest: &str,
) -> Option<HeldCallRefusal> {
    let same_session = held.context_id.as_ref() == Some(claim.context_id)
        && held.owner.as_ref() == Some(claim.owner)
        && held.requested_by == *claim.owner;
    if !same_session {
        return Some(HeldCallRefusal::OtherSession);
    }
    if held.tool_name != *tool {
        return Some(HeldCallRefusal::OtherTool);
    }
    if held.args_digest != digest {
        return Some(HeldCallRefusal::OtherArguments);
    }
    if held.consumed {
        return Some(HeldCallRefusal::Spent);
    }
    let allowed = [ApprovalStatus::Approved, ApprovalStatus::AllowedForSession]
        .iter()
        .any(|status| status.as_str() == held.status);
    if allowed {
        return None;
    }
    if held.status == ApprovalStatus::Pending.as_str() {
        return Some(HeldCallRefusal::NotAllowed);
    }
    Some(HeldCallRefusal::Denied)
}

impl ApprovalService {
    pub async fn admit_held(&self, claim: &HeldCallClaim<'_>) -> SessionsResult<HeldCallAdmission> {
        let owned = self
            .repo()
            .find_session(claim.context_id)
            .await?
            .is_some_and(|session| session.user_id == *claim.owner);
        if !owned {
            return Ok(HeldCallAdmission::Refused(HeldCallRefusal::OtherSession));
        }
        let tool = engine_tool_name(claim.server, claim.tool);
        let Some(call_id) = claim.call_id else {
            return self
                .standing(claim.context_id, &tool, HeldCallRefusal::Missing)
                .await;
        };
        let Some(held) = self.links.find_held(call_id).await? else {
            return Ok(HeldCallAdmission::Refused(HeldCallRefusal::Unknown));
        };
        let digest = args_digest(claim.arguments);
        match mismatch(&held, claim, &tool, &digest) {
            Some(HeldCallRefusal::NotAllowed) => {
                self.standing(claim.context_id, &tool, HeldCallRefusal::NotAllowed)
                    .await
            },
            Some(refusal) => Ok(HeldCallAdmission::Refused(refusal)),
            None => {
                let spent = self
                    .links
                    .update_spent(&HeldCallSpend {
                        call_id,
                        context_id: claim.context_id,
                        owner: claim.owner,
                        tool_name: &tool,
                        args_digest: &digest,
                    })
                    .await?;
                Ok(if spent {
                    HeldCallAdmission::Spent
                } else {
                    HeldCallAdmission::Refused(HeldCallRefusal::Spent)
                })
            },
        }
    }

    async fn standing(
        &self,
        context_id: &ContextId,
        tool: &McpToolName,
        otherwise: HeldCallRefusal,
    ) -> SessionsResult<HeldCallAdmission> {
        Ok(
            if self
                .sessions
                .tool_granted(context_id, tool.as_str())
                .await?
            {
                HeldCallAdmission::Standing
            } else {
                HeldCallAdmission::Refused(otherwise)
            },
        )
    }
}
