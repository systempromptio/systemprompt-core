//! The hold of a governed call from a caller with no session (an A2A runtime
//! or a direct MCP client) that the governance chain held for approval.
//!
//! The held call is bound to its requester, the managed MCP server, the tool
//! and the digest of the input, and no session holds it. A retry with the
//! same input rejoins the newest such held call still pending or allowed and
//! unspent; otherwise a new one is opened and its requester is notified. The
//! hold then waits up to the request's `wait` for the requester's decision:
//! one still pending answers its call id, and a decided one is settled
//! through the ledger's admission, which spends an allow once or names why it
//! is refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use systemprompt_governance::policy::{
    ApprovalOutcome, NewApprovalRequest, OpenHold, args_digest, wait_for_decision,
};
use systemprompt_identifiers::{CallId, UserId};
use systemprompt_models::notifications::{
    APPROVAL_SUBJECT, Attention, NotificationEvent, NotificationKind, SubjectRef,
};
use systemprompt_models::sessions::HeldTarget;
use systemprompt_traits::{
    HeldCallAdmission, HeldCallClaim, HeldCallRefusal, HeldHolder, HoldOutcome, HoldRequest,
};

use super::{APPROVAL_REQUESTED_KIND, ApprovalService};
use crate::sessions::SessionsResult;

impl ApprovalService {
    pub async fn hold_for_caller(&self, request: &HoldRequest<'_>) -> SessionsResult<HoldOutcome> {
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
        self.store
            .open_unique(&NewApprovalRequest {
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
            })
            .await?;
        self.notify_caller(request.owner, &call_id).await?;
        Ok(call_id)
    }

    async fn notify_caller(&self, owner: &UserId, call_id: &CallId) -> SessionsResult<()> {
        let Some(sink) = self
            .notifications
            .as_ref()
            .filter(|sink| sink.is_available())
        else {
            tracing::debug!(call_id = %call_id, "notifications unavailable; approval not notified");
            return Ok(());
        };
        let event = NotificationEvent::new(
            NotificationKind::new(APPROVAL_REQUESTED_KIND)?,
            owner.clone(),
            Utc::now(),
        )
        .with_actor_is_system(true)
        .with_subject(SubjectRef::new(APPROVAL_SUBJECT, call_id.as_str()))
        .with_direct_recipient(owner.clone(), Some(Attention::Human))
        .with_sender_attention(Attention::Human);
        let mut conn = self.repo().pool().acquire().await?;
        sink.emit(&mut *conn, &event).await?;
        Ok(())
    }
}
