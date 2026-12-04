//! [`ApprovalDecider`]: the decision on a held call, checked against the
//! instance's governance chain.
//!
//! It is built from the approval service and the [`DecisionPolicy`] over the
//! host's governance watch, which exists only once the API context has sealed
//! its host seeds, so it is provided in that phase; a host with no governance
//! watch has no decider and no allow can be recorded on it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::prelude::{ProvideError, Resolved};
use systemprompt_governance::policy::{
    ApprovalRepository, ApprovalStatus, ApprovalVerdict, GovernanceEngine,
};
use systemprompt_identifiers::{CallId, ContextId, UserId};
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalDecisionResponse, DecisionRecording,
};
use systemprompt_traits::ConfigWatch;

use super::granted::{allowed_once_only, unseen_input};
use super::{ApprovalService, expired_response, recorded_response};
use crate::approvals::DecisionPolicy;
use crate::sessions::service::Routed;
use crate::sessions::{SessionRepository, SessionsError, SessionsResult};

/// The approval service with the governance chain every allow is checked
/// against.
#[derive(Debug, Clone)]
pub struct ApprovalDecider {
    approvals: ApprovalService,
    policy: DecisionPolicy,
}

impl ApprovalDecider {
    #[must_use]
    pub const fn new(approvals: ApprovalService, policy: DecisionPolicy) -> Self {
        Self { approvals, policy }
    }

    pub fn provide(r: &Resolved<'_>) -> Result<Self, ProvideError> {
        Ok(Self::new(
            r.get::<ApprovalService>()?,
            DecisionPolicy::new(r.get::<ConfigWatch<GovernanceEngine>>()?),
        ))
    }

    #[must_use]
    pub const fn approvals(&self) -> &ApprovalService {
        &self.approvals
    }

    pub(super) const fn policy(&self) -> &DecisionPolicy {
        &self.policy
    }

    pub async fn decide(
        &self,
        owner: &UserId,
        call_id: &CallId,
        decision: &ApprovalDecision,
        seen: Option<&str>,
    ) -> SessionsResult<ApprovalDecisionResponse> {
        let (request, session) = self.approvals.owned(owner, call_id).await?;
        let decider = self
            .approvals
            .users
            .find_by_id(owner)
            .await
            .map_err(SessionsError::Decider)?;
        if !matches!(decision, ApprovalDecision::Deny { .. }) {
            let roles = decider
                .as_ref()
                .map_or(&[][..], |user| user.roles.as_slice());
            unseen_input(&request, seen)?;
            if let Some(refusal) = self.refusal(&request, owner, roles) {
                return Err(SessionsError::ApprovalPolicyDenied {
                    call_id: call_id.clone(),
                    refusal,
                });
            }
        }
        let username = decider.map_or_else(|| owner.as_str().to_owned(), |user| user.name);
        let (status, note) = match decision {
            ApprovalDecision::Allow => (ApprovalStatus::Approved, None),
            ApprovalDecision::AllowForSession if allowed_once_only(&session, &request)? => {
                (ApprovalStatus::Approved, None)
            },
            ApprovalDecision::AllowForSession => (ApprovalStatus::AllowedForSession, None),
            ApprovalDecision::Deny { feedback } => (ApprovalStatus::Denied, feedback.as_deref()),
        };
        let verdict = ApprovalVerdict {
            status,
            approver_id: owner,
            approver_username: &username,
            note,
        };
        let context_id = &session.context_id;
        let mut tx = self.approvals.repo().pool().begin().await?;
        let locked = SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        if let Some(resolved) = ApprovalRepository::resolve_in(&mut tx, call_id, &verdict).await? {
            let response = recorded_response(&resolved, DecisionRecording::Recorded)?;
            let routed = self
                .approvals
                .apply_recorded_in_tx(&mut tx, context_id, &locked, &request, &response, owner)
                .await?;
            tx.commit().await?;
            if let Some(Routed::Handoff(handoff)) = routed {
                self.approvals.sessions.hand_off(handoff, false).await?;
            }
            return Ok(response);
        }
        tx.rollback().await?;
        self.after_lost_race(&session.context_id, call_id).await
    }

    async fn after_lost_race(
        &self,
        context_id: &ContextId,
        call_id: &CallId,
    ) -> SessionsResult<ApprovalDecisionResponse> {
        let current = self
            .approvals
            .store
            .find(call_id)
            .await?
            .ok_or_else(|| SessionsError::ApprovalNotFound(call_id.clone()))?;
        if current.status != ApprovalStatus::Pending {
            return recorded_response(&current, DecisionRecording::AlreadyDecided);
        }
        if let Some(decided_at) = self.approvals.store.expire_one(call_id).await? {
            self.approvals
                .apply_timed_out(context_id, call_id, decided_at)
                .await?;
            return Ok(expired_response(call_id, decided_at));
        }
        let settled = self
            .approvals
            .store
            .find(call_id)
            .await?
            .ok_or_else(|| SessionsError::ApprovalNotFound(call_id.clone()))?;
        if settled.status == ApprovalStatus::Pending {
            return Err(SessionsError::UndecidedApproval(call_id.clone()));
        }
        recorded_response(&settled, DecisionRecording::AlreadyDecided)
    }
}
