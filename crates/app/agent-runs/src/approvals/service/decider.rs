//! [`ApprovalDecider`]: the decision on a held call, checked against the
//! instance's governance chain and sealed.
//!
//! It is built from the approval service and the [`DecisionPolicy`] over the
//! host's governance watch, which exists only once the API context has sealed
//! its host seeds, so it is provided in that phase; a host with no governance
//! watch has no decider and no allow can be recorded on it.
//!
//! The decider is the one writer of a decision
//! (`ApprovalRepository::record_decision_in`; a source gate keeps every other
//! caller and every other write of the decision columns out). Only the held
//! call's requester decides it. An allow is recorded with the end of its
//! window, the row's own hold length counted from the decision on the
//! service's clock, and the [`DecisionSealer`]'s seal over the decision, the
//! requester, the session that holds the call, the managed MCP server and
//! tool, the held input's digest, the approver, the decision time and that
//! window; a host that cannot seal records no allow and answers
//! [`SessionsError::DecisionSealUnavailable`]. A held call no session holds is
//! decided in one transaction with no session record to lock or settle, and an
//! allow for the session given to it is recorded as a single allow. An allow
//! for the session of a remote role's Drive write is refused
//! ([`SessionsError::SessionAllowUnavailable`]) before anything is recorded:
//! each write is allowed once. Recording a
//! decision, or finding the held call past its time, marks its owner notice
//! read.
//!
//! [`DecisionSealer`]: super::DecisionSealer
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, SubsecRound, Utc};
use systemprompt_extension::DynNotificationInbox;
use systemprompt_extension::prelude::{ProvideError, Resolved};
use systemprompt_governance::policy::{
    ApprovalRepository, ApprovalRequest, ApprovalStatus, ApprovalVerdict, GovernanceEngine,
    SealedAllow,
};
use systemprompt_identifiers::{CallId, ContextId, UserId};
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalDecisionResponse, DecisionRecording, HeldTarget,
};
use systemprompt_traits::ConfigWatch;

use super::granted::{SessionAllow, held_target, session_allow, unseen_input};
use super::proposal::NotificationRules;
use super::seal::SealInput;
use super::{ApprovalService, expired_response, recorded_response};
use crate::approvals::DecisionPolicy;
use crate::approvals::repository::HeldCallRow;
use crate::sessions::service::Routed;
use crate::sessions::{SessionRepository, SessionRow, SessionsError, SessionsResult};

/// The approval service with the governance chain every allow is checked
/// against.
#[derive(Debug, Clone)]
pub struct ApprovalDecider {
    pub(super) approvals: ApprovalService,
    policy: DecisionPolicy,
    pub(super) rules: NotificationRules,
}

fn status_of<'d>(
    decision: &'d ApprovalDecision,
    session: Option<&SessionRow>,
    request: &ApprovalRequest,
    target: Option<&HeldTarget>,
) -> SessionsResult<(ApprovalStatus, Option<&'d str>)> {
    Ok(match decision {
        ApprovalDecision::Allow => (ApprovalStatus::Approved, None),
        ApprovalDecision::AllowForSession => match session_allow(session, request, target)? {
            SessionAllow::Granted => (ApprovalStatus::AllowedForSession, None),
            SessionAllow::Once => (ApprovalStatus::Approved, None),
            SessionAllow::Refused => {
                return Err(SessionsError::SessionAllowUnavailable(
                    request.call_id.clone(),
                ));
            },
        },
        ApprovalDecision::Deny { feedback } => (ApprovalStatus::Denied, feedback.as_deref()),
    })
}

impl ApprovalDecider {
    #[must_use]
    pub const fn new(approvals: ApprovalService, policy: DecisionPolicy) -> Self {
        Self {
            approvals,
            policy,
            rules: NotificationRules(None),
        }
    }

    pub fn provide(r: &Resolved<'_>) -> Result<Self, ProvideError> {
        Ok(Self::new(
            r.get::<ApprovalService>()?,
            DecisionPolicy::new(r.get::<ConfigWatch<GovernanceEngine>>()?),
        )
        .with_notification_rules(r.optional::<DynNotificationInbox>()))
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
        let held = self
            .approvals
            .links
            .find_held(call_id)
            .await?
            .ok_or_else(|| SessionsError::ApprovalNotFound(call_id.clone()))?;
        let (status, note) = status_of(
            decision,
            session.as_ref(),
            &request,
            held_target(&held).as_ref(),
        )?;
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
        let decided_at = self.approvals.now().trunc_subsecs(6);
        let admits_until = decided_at + (request.expires_at - request.created_at);
        let seal = if status.allows() {
            Some(self.sealed(&held, (call_id, status, owner), (decided_at, admits_until))?)
        } else {
            None
        };
        let verdict = ApprovalVerdict {
            status,
            approver_id: owner,
            approver_username: &username,
            note,
            decided_at,
            admits: seal
                .as_deref()
                .map(|seal| SealedAllow { admits_until, seal }),
        };
        let response = match session {
            Some(session) => {
                self.record_for_session(&session, &request, &verdict)
                    .await?
            },
            None => self.record_sessionless(&request, &verdict).await?,
        };
        Ok(self.settle_proposal(&held, &request, response).await)
    }

    fn sealed(
        &self,
        held: &HeldCallRow,
        (call_id, status, approver): (&CallId, ApprovalStatus, &UserId),
        (decided_at, admits_until): (DateTime<Utc>, DateTime<Utc>),
    ) -> SessionsResult<String> {
        self.approvals
            .sealer
            .seal(&SealInput {
                call_id,
                status,
                requested_by: &held.requested_by,
                context_id: held.context_id.as_ref(),
                server: held.mcp_server.as_ref(),
                tool: held.mcp_tool.as_ref(),
                args_digest: &held.args_digest,
                approver,
                decided_at,
                admits_until,
            })
            .ok_or_else(|| SessionsError::DecisionSealUnavailable(call_id.clone()))
    }

    async fn record_for_session(
        &self,
        session: &SessionRow,
        request: &ApprovalRequest,
        verdict: &ApprovalVerdict<'_>,
    ) -> SessionsResult<ApprovalDecisionResponse> {
        let call_id = &request.call_id;
        let context_id = &session.context_id;
        let mut tx = self.approvals.repo().pool().begin().await?;
        let locked = SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        if let Some(recorded) =
            ApprovalRepository::record_decision_in(&mut tx, call_id, verdict).await?
        {
            let response = recorded_response(&recorded, DecisionRecording::Recorded)?;
            let routed = self
                .approvals
                .apply_recorded_in_tx(
                    &mut tx,
                    context_id,
                    &locked,
                    request,
                    &response,
                    verdict.approver_id,
                )
                .await?;
            tx.commit().await?;
            if let Some(Routed::Handoff(handoff)) = routed {
                self.approvals.sessions.hand_off(handoff, false).await?;
            }
            return Ok(response);
        }
        tx.rollback().await?;
        self.after_lost_race(Some(context_id), call_id).await
    }

    async fn record_sessionless(
        &self,
        request: &ApprovalRequest,
        verdict: &ApprovalVerdict<'_>,
    ) -> SessionsResult<ApprovalDecisionResponse> {
        let call_id = &request.call_id;
        let mut tx = self.approvals.repo().pool().begin().await?;
        if let Some(recorded) =
            ApprovalRepository::record_decision_in(&mut tx, call_id, verdict).await?
        {
            let response = recorded_response(&recorded, DecisionRecording::Recorded)?;
            self.approvals
                .settle_notice(&mut tx, &request.requested_by, call_id)
                .await?;
            tx.commit().await?;
            return Ok(response);
        }
        tx.rollback().await?;
        self.after_lost_race(None, call_id).await
    }

    async fn after_lost_race(
        &self,
        context_id: Option<&ContextId>,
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
            match context_id {
                Some(context_id) => {
                    self.approvals
                        .apply_timed_out(context_id, call_id, decided_at)
                        .await?;
                },
                None => self.approvals.settle_sessionless_notice(call_id).await?,
            }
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
