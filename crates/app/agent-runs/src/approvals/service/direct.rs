//! The hold of a governed call from a caller with no session (an A2A runtime
//! or a direct MCP client) that the governance chain held for approval.
//!
//! The held call is bound to its requester, the managed MCP server, the tool
//! and the digest of the input, and no session holds it. A retry with the
//! same input rejoins the newest such held call still pending or allowed and
//! unspent; otherwise a new one is opened and its requester is notified with
//! the same owner notice a session's held call raises, naming the held call
//! alone. The held call and its notice are written in one transaction: a
//! notice that cannot be recorded leaves no held call behind. The hold then
//! waits up to the request's `wait` for the requester's decision: one still
//! pending answers its call id, and a decided one is settled through the
//! ledger's admission, which spends an allow once or names why it is refused.
//!
//! A hold naming a rule under the `settings_proposal:` prefix is refused
//! (`not_allowed`) and nothing is opened: only the settings proposal tool
//! opens such a held call, through the service's own hold.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::policy::{
    ApprovalOutcome, ApprovalRepository, NewApprovalRequest, OpenHold, args_digest,
    wait_for_decision,
};
use systemprompt_identifiers::CallId;
use systemprompt_models::sessions::{HeldTarget, SETTINGS_PROPOSAL_RULE_PREFIX};
use systemprompt_traits::{
    HeldCallAdmission, HeldCallClaim, HeldCallRefusal, HeldHolder, HoldOutcome, HoldRequest,
};

use super::ApprovalService;
use super::settle::HeldNotice;
use crate::sessions::SessionsResult;

impl ApprovalService {
    pub async fn hold_for_caller(&self, request: &HoldRequest<'_>) -> SessionsResult<HoldOutcome> {
        if request.rule.starts_with(SETTINGS_PROPOSAL_RULE_PREFIX) {
            tracing::warn!(
                rule = request.rule,
                server = %request.server,
                "a hold named a rule reserved for settings proposals; nothing is held"
            );
            return Ok(HoldOutcome::Refused(HeldCallRefusal::NotAllowed));
        }
        self.hold_any_rule(request).await
    }

    pub(super) async fn hold_any_rule(
        &self,
        request: &HoldRequest<'_>,
    ) -> SessionsResult<HoldOutcome> {
        let digest = args_digest(request.arguments);
        let open = self
            .store
            .find_open_hold(&OpenHold {
                requested_by: request.owner,
                server: request.server,
                tool: request.tool,
                args_digest: &digest,
            })
            .await?;
        let call_id = match open {
            Some(call_id) => call_id,
            None => self.open_for_caller(request).await?,
        };
        match wait_for_decision(&self.store, &call_id, request.wait, request.owner).await {
            ApprovalOutcome::StillPending(_) => Ok(HoldOutcome::Pending(call_id)),
            ApprovalOutcome::Missing => Ok(HoldOutcome::Refused(HeldCallRefusal::Unknown)),
            ApprovalOutcome::Approved(_)
            | ApprovalOutcome::Denied(_)
            | ApprovalOutcome::Expired(_) => {
                let claim = HeldCallClaim {
                    holder: HeldHolder::Caller,
                    owner: request.owner,
                    call_id: Some(&call_id),
                    server: request.server,
                    tool: request.tool,
                    arguments: request.arguments,
                };
                Ok(match self.admit_held(&claim).await? {
                    HeldCallAdmission::Spent | HeldCallAdmission::Standing => {
                        HoldOutcome::Admitted(call_id)
                    },
                    HeldCallAdmission::Refused(refusal) => HoldOutcome::Refused(refusal),
                })
            },
        }
    }

    async fn open_for_caller(&self, request: &HoldRequest<'_>) -> SessionsResult<CallId> {
        let call_id = CallId::generate();
        let target = HeldTarget {
            server: request.server.clone(),
            tool: request.tool.clone(),
        };
        let mut tx = self.repo().pool().begin().await?;
        ApprovalRepository::open_unique_in(
            &mut tx,
            &NewApprovalRequest {
                call_id: &call_id,
                tool_name: &target.governed_name(),
                server_name: request.server,
                target: Some(&target),
                arguments: request.arguments,
                requested_by: request.owner,
                session_id: None,
                trace_id: None,
                rule: request.rule,
                expires_in_seconds: request.expiry.as_secs(),
            },
        )
        .await?;
        let notice = HeldNotice {
            owner: request.owner,
            call_id: &call_id,
            session: None,
        };
        self.notify_requested(&mut tx, &notice).await?;
        tx.commit().await?;
        Ok(call_id)
    }
}
