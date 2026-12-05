//! Admitting a held call's `tools/call` against its held calls: the single
//! spend of an allow, or the session's standing grant.
//!
//! A claim names its holder. A remote role's session is the one named by its
//! credential, so it must exist and belong to the claim's owner; a caller with
//! no session holds only the held calls no session holds. A held call names
//! the managed MCP server and the tool it was held for, each compared exactly
//! with the server the proxy resolved and the tool the frame names, and the
//! digest of the input the owner was shown ([`args_digest`], the digest the
//! decision is bound to); a held call with no server and tool (asked for any
//! other engine tool) never admits a call. A call that names a held call is
//! decided by that held call alone: its allow is spent once, and one still
//! pending, denied, expired or spent is refused even when the session holds
//! a standing grant. A call that names none is admitted only by a standing
//! grant for its exact server and tool in that session, honoured until the
//! session ends; a standing grant is not spent, and each call it admits is
//! still evaluated by the governance chain.
//!
//! An allow admits only when the approval decider recorded it for the held
//! call's own requester (`approval_other_decider` otherwise), its seal over
//! the row's decision, requester, session, server, tool and input verifies
//! under this host's [`DecisionSealer`] (`approval_unsealed` otherwise,
//! logged) and its window has not ended on the service's clock
//! (`approval_expired`). A standing grant is honoured only when its seal
//! verifies over the session grant it was recorded as, so a single allow,
//! spent or not, whose status was rewritten never stands. The spend is
//! governance's single `UPDATE` on `approval_requests`, which repeats those
//! conditions and compares the sealed columns, the decision included, with
//! the values verified here; it is asked for only after the holder and the held
//! call were read as the claim's, so a held call that belongs to anyone else is
//! refused unspent.
//!
//! [`DecisionSealer`]: super::DecisionSealer
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_governance::policy::{ApprovalStatus, HeldSpend, VerifiedAllow, args_digest};
use systemprompt_identifiers::CallId;
use systemprompt_traits::{HeldCallAdmission, HeldCallClaim, HeldCallRefusal, HeldHolder};

use super::ApprovalService;
use super::seal::SealInput;
use crate::approvals::repository::{HeldCallRow, HeldCallScope};
use crate::sessions::SessionsResult;

struct Sealed {
    status: ApprovalStatus,
    decided_at: DateTime<Utc>,
    admits_until: DateTime<Utc>,
    seal: String,
}

impl Sealed {
    fn allow(&self) -> VerifiedAllow<'_> {
        VerifiedAllow {
            status: self.status,
            decided_at: self.decided_at,
            admits_until: self.admits_until,
            seal: &self.seal,
        }
    }
}

fn mismatch(
    held: &HeldCallRow,
    claim: &HeldCallClaim<'_>,
    digest: &str,
) -> Option<HeldCallRefusal> {
    let same_holder = match claim.holder {
        HeldHolder::Session(context_id) => {
            held.context_id.as_ref() == Some(context_id) && held.owner.as_ref() == Some(claim.owner)
        },
        HeldHolder::Caller => held.context_id.is_none(),
    };
    if !same_holder || held.requested_by != *claim.owner {
        return Some(HeldCallRefusal::OtherSession);
    }
    let same_target = held.mcp_server.as_ref() == Some(claim.server)
        && held.mcp_tool.as_ref() == Some(claim.tool);
    if !same_target {
        return Some(HeldCallRefusal::OtherTool);
    }
    if held.args_digest != digest {
        return Some(HeldCallRefusal::OtherArguments);
    }
    if held.consumed {
        return Some(HeldCallRefusal::Spent);
    }
    match held.status {
        ApprovalStatus::Approved | ApprovalStatus::AllowedForSession => None,
        ApprovalStatus::Pending => Some(HeldCallRefusal::NotAllowed),
        ApprovalStatus::Denied | ApprovalStatus::Expired => Some(HeldCallRefusal::Denied),
    }
}

impl ApprovalService {
    pub async fn admit_held(&self, claim: &HeldCallClaim<'_>) -> SessionsResult<HeldCallAdmission> {
        if let HeldHolder::Session(context_id) = claim.holder {
            let owned = self
                .repo()
                .find_session(context_id)
                .await?
                .is_some_and(|session| session.user_id == *claim.owner);
            if !owned {
                return Ok(HeldCallAdmission::Refused(HeldCallRefusal::OtherSession));
            }
        }
        let Some(call_id) = claim.call_id else {
            return self.admit_standing(claim).await;
        };
        let Some(held) = self.links.find_held(call_id).await? else {
            return Ok(HeldCallAdmission::Refused(HeldCallRefusal::Unknown));
        };
        let digest = args_digest(claim.arguments);
        if let Some(refusal) = mismatch(&held, claim, &digest) {
            return Ok(HeldCallAdmission::Refused(refusal));
        }
        let sealed = match self.verified(call_id, &held).await? {
            Ok(sealed) => sealed,
            Err(refusal) => return Ok(HeldCallAdmission::Refused(refusal)),
        };
        let context_id = match claim.holder {
            HeldHolder::Session(context_id) => Some(context_id),
            HeldHolder::Caller => None,
        };
        let spend = HeldSpend {
            call_id,
            context_id,
            requested_by: claim.owner,
            server: claim.server,
            tool: claim.tool,
            args_digest: &digest,
            allow: sealed.allow(),
        };
        Ok(if self.store.update_spent(&spend).await? {
            HeldCallAdmission::Spent
        } else {
            HeldCallAdmission::Refused(HeldCallRefusal::Spent)
        })
    }

    async fn admit_standing(&self, claim: &HeldCallClaim<'_>) -> SessionsResult<HeldCallAdmission> {
        let HeldHolder::Session(context_id) = claim.holder else {
            return Ok(HeldCallAdmission::Refused(HeldCallRefusal::Missing));
        };
        let scope = HeldCallScope {
            context_id,
            owner: claim.owner,
            server: claim.server,
            tool: claim.tool,
        };
        Ok(if self.has_standing(&scope).await? {
            HeldCallAdmission::Standing
        } else {
            HeldCallAdmission::Refused(HeldCallRefusal::Missing)
        })
    }

    async fn verified(
        &self,
        call_id: &CallId,
        held: &HeldCallRow,
    ) -> SessionsResult<Result<Sealed, HeldCallRefusal>> {
        let Some(decision) = self.store.find_decision(call_id).await? else {
            return Ok(Err(HeldCallRefusal::Unknown));
        };
        if !decision.by_requester() {
            return Ok(Err(HeldCallRefusal::OtherDecider));
        }
        let (Some(approver), Some(decided_at), Some(admits_until), Some(seal)) = (
            decision.approver_id.as_ref(),
            decision.decided_at,
            decision.admits_until,
            decision.seal.as_deref(),
        ) else {
            tracing::warn!(call_id = %call_id, "an allow without its seal is not spendable");
            return Ok(Err(HeldCallRefusal::Unsealed));
        };
        let input = SealInput {
            call_id,
            status: held.status,
            requested_by: &held.requested_by,
            context_id: held.context_id.as_ref(),
            server: held.mcp_server.as_ref(),
            tool: held.mcp_tool.as_ref(),
            args_digest: &held.args_digest,
            approver,
            decided_at,
            admits_until,
        };
        if !decision.by_decider() || !self.sealer.verifies(&input, seal) {
            tracing::warn!(call_id = %call_id, "an allow whose seal does not verify is not spendable");
            return Ok(Err(HeldCallRefusal::Unsealed));
        }
        if !decision.admits_at(self.now()) {
            return Ok(Err(HeldCallRefusal::Expired));
        }
        Ok(Ok(Sealed {
            status: held.status,
            decided_at,
            admits_until,
            seal: seal.to_owned(),
        }))
    }

    pub(super) async fn has_standing(&self, scope: &HeldCallScope<'_>) -> SessionsResult<bool> {
        let grants = self.links.find_standing(scope).await?;
        Ok(grants.iter().any(|grant| {
            let input = SealInput {
                call_id: &grant.call_id,
                status: grant.status,
                requested_by: &grant.requested_by,
                context_id: Some(&grant.context_id),
                server: Some(&grant.server),
                tool: Some(&grant.tool),
                args_digest: &grant.args_digest,
                approver: &grant.approver_id,
                decided_at: grant.decided_at,
                admits_until: grant.admits_until,
            };
            let verified = self.sealer.verifies(&input, &grant.seal);
            if !verified {
                tracing::warn!(
                    call_id = %grant.call_id,
                    "a session grant whose seal does not verify is not honoured"
                );
            }
            verified
        }))
    }
}
