//! Admitting a remote role's `tools/call` against its held calls: the
//! single spend of an allow, or the session's standing grant.
//!
//! The claim's session is the one named by the role's credential, so it must
//! exist and belong to the claim's owner. A held call names the managed MCP
//! server and the tool it was held for, each compared exactly with the
//! server the proxy resolved and the tool the frame names, and the digest of
//! the input the owner was shown ([`args_digest`], the digest the decision
//! is bound to); a held call with no server and tool (asked for any other
//! engine tool) never admits a call. A call that names a held call is
//! decided by that held call alone: its allow is spent once, and one still
//! pending, denied, expired or spent is refused even when the session holds
//! a standing grant. A call that names none is admitted only by a standing
//! grant for its exact server and tool in that session, honoured while the
//! session is running or awaiting approval; a standing grant is not spent,
//! and each call it admits is still evaluated by the governance chain.
//!
//! The spend is governance's single `UPDATE` on `approval_requests`; it is
//! asked for only after the claim's session was read as the owner's and the
//! held call was read with its session's owner equal to the claim's, so a
//! held call whose session belongs to anyone else is refused unspent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::policy::{ApprovalStatus, HeldSpend, args_digest};
use systemprompt_traits::{HeldCallAdmission, HeldCallClaim, HeldCallRefusal};

use super::ApprovalService;
use crate::approvals::repository::{HeldCallRow, HeldCallScope};
use crate::sessions::SessionsResult;

fn mismatch(
    held: &HeldCallRow,
    scope: &HeldCallScope<'_>,
    digest: &str,
) -> Option<HeldCallRefusal> {
    let same_session = held.context_id.as_ref() == Some(scope.context_id)
        && held.owner.as_ref() == Some(scope.owner)
        && held.requested_by == *scope.owner;
    if !same_session {
        return Some(HeldCallRefusal::OtherSession);
    }
    let same_target = held.mcp_server.as_ref() == Some(scope.server)
        && held.mcp_tool.as_ref() == Some(scope.tool);
    if !same_target {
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
        let scope = HeldCallScope {
            context_id: claim.context_id,
            owner: claim.owner,
            server: claim.server,
            tool: claim.tool,
        };
        let Some(call_id) = claim.call_id else {
            return Ok(if self.links.find_standing(&scope).await? {
                HeldCallAdmission::Standing
            } else {
                HeldCallAdmission::Refused(HeldCallRefusal::Missing)
            });
        };
        let Some(held) = self.links.find_held(call_id).await? else {
            return Ok(HeldCallAdmission::Refused(HeldCallRefusal::Unknown));
        };
        let digest = args_digest(claim.arguments);
        if let Some(refusal) = mismatch(&held, &scope, &digest) {
            return Ok(HeldCallAdmission::Refused(refusal));
        }
        let spend = HeldSpend {
            call_id,
            context_id: scope.context_id,
            requested_by: scope.owner,
            server: scope.server,
            tool: scope.tool,
            args_digest: &digest,
        };
        Ok(if self.store.update_spent(&spend).await? {
            HeldCallAdmission::Spent
        } else {
            HeldCallAdmission::Refused(HeldCallRefusal::Spent)
        })
    }
}
