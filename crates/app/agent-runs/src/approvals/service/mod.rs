//! [`ApprovalService`]: the owner's view of held calls, the decision, the
//! request notification and the timeout.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_extension::DynNotificationSink;
use systemprompt_governance::policy::{
    ApprovalRepository, ApprovalRequest, ApprovalStatus, ApprovalVerdict,
};
use systemprompt_identifiers::{CallId, UserId};
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalDecisionResponse, ApprovalOutcome, ApprovalView, DecisionRecording,
    PendingApprovals, PolicyWidening,
};
use systemprompt_users::UserRepository;

use super::policy::DecisionPolicy;
use super::repository::ApprovalLinkRepository;
use crate::sessions::service::{Routed, summary_of};
use crate::sessions::{
    SessionRepository, SessionRow, SessionService, SessionsError, SessionsResult,
};

mod granted;
mod settle;

use granted::{allowed_once_only, unseen_input};

pub const APPROVAL_REQUESTED_KIND: &str = "session.approval_requested";

#[derive(Clone)]
pub struct ApprovalService {
    sessions: SessionService,
    links: ApprovalLinkRepository,
    store: ApprovalRepository,
    users: Arc<UserRepository>,
    notifications: Option<DynNotificationSink>,
    policy: Option<DecisionPolicy>,
}

impl std::fmt::Debug for ApprovalService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApprovalService")
            .field("notifications", &self.notifications.is_some())
            .field("policy", &self.policy.is_some())
            .finish_non_exhaustive()
    }
}

fn outcome_of(request: &ApprovalRequest) -> Option<ApprovalOutcome> {
    match request.status {
        ApprovalStatus::Pending => None,
        ApprovalStatus::Approved => Some(ApprovalOutcome::Allowed),
        ApprovalStatus::AllowedForSession => Some(ApprovalOutcome::AllowedForSession),
        ApprovalStatus::Denied => Some(ApprovalOutcome::Denied {
            feedback: request.decision_note.clone(),
        }),
        ApprovalStatus::Expired => Some(ApprovalOutcome::TimedOut),
    }
}

fn expired_response(call_id: &CallId, decided_at: DateTime<Utc>) -> ApprovalDecisionResponse {
    ApprovalDecisionResponse {
        call_id: call_id.clone(),
        recording: DecisionRecording::Expired,
        outcome: ApprovalOutcome::TimedOut,
        decided_by: None,
        decided_by_name: None,
        decided_at,
    }
}

fn recorded_response(
    request: &ApprovalRequest,
    recording: DecisionRecording,
) -> SessionsResult<ApprovalDecisionResponse> {
    let outcome = outcome_of(request)
        .ok_or_else(|| SessionsError::UndecidedApproval(request.call_id.clone()))?;
    if matches!(outcome, ApprovalOutcome::TimedOut) {
        return Ok(expired_response(
            &request.call_id,
            request.decided_at.unwrap_or(request.expires_at),
        ));
    }
    Ok(ApprovalDecisionResponse {
        call_id: request.call_id.clone(),
        recording,
        outcome,
        decided_by: request.approver_id.clone(),
        decided_by_name: request.approver_username.clone(),
        decided_at: request.decided_at.unwrap_or_else(Utc::now),
    })
}

impl ApprovalService {
    #[must_use]
    pub fn new(
        sessions: SessionService,
        links: ApprovalLinkRepository,
        store: ApprovalRepository,
        users: Arc<UserRepository>,
        notifications: Option<DynNotificationSink>,
    ) -> Self {
        Self {
            sessions,
            links,
            store,
            users,
            notifications,
            policy: None,
        }
    }

    #[must_use]
    pub fn with_policy(mut self, policy: DecisionPolicy) -> Self {
        self.policy = Some(policy);
        self
    }

    #[must_use]
    pub const fn links(&self) -> &ApprovalLinkRepository {
        &self.links
    }

    const fn repo(&self) -> &SessionRepository {
        self.sessions.repository()
    }

    async fn owned(
        &self,
        owner: &UserId,
        call_id: &CallId,
    ) -> SessionsResult<(ApprovalRequest, SessionRow)> {
        let (request, session) = self.held(call_id).await?;
        if session.user_id != *owner {
            return Err(SessionsError::ApprovalNotFound(call_id.clone()));
        }
        Ok((request, session))
    }

    async fn held(&self, call_id: &CallId) -> SessionsResult<(ApprovalRequest, SessionRow)> {
        let missing = || SessionsError::ApprovalNotFound(call_id.clone());
        let request = self.store.find(call_id).await?.ok_or_else(missing)?;
        let context_id = self
            .links
            .find_session_of(call_id)
            .await?
            .ok_or_else(missing)?;
        let session = self
            .repo()
            .find_session(&context_id)
            .await?
            .ok_or_else(missing)?;
        Ok((request, session))
    }

    async fn view_of(
        &self,
        request: &ApprovalRequest,
        session: &SessionRow,
        widening: Option<PolicyWidening>,
    ) -> SessionsResult<ApprovalView> {
        let summary = summary_of(session)?;
        let widening = match widening {
            Some(widening) => Some(widening),
            None => self
                .links
                .find_widening(&session.context_id, &request.call_id)
                .await?
                .map(serde_json::from_value)
                .transpose()?,
        };
        Ok(ApprovalView {
            call_id: request.call_id.clone(),
            context_id: session.context_id.clone(),
            agent: summary.agent,
            mode: summary.mode,
            provenance: summary.provenance,
            tool: request.tool_name.as_str().to_owned(),
            summary: self.sessions.redaction().summary(&request.arguments),
            input_hash: request.args_digest.clone(),
            widening,
            rule: Some(request.rule.clone()).filter(|rule| !rule.is_empty()),
            requested_at: request.created_at,
            expires_at: request.expires_at,
        })
    }

    pub async fn pending(&self, owner: &UserId) -> SessionsResult<PendingApprovals> {
        let mut approvals = Vec::new();
        for link in self.links.list_pending_for(owner).await? {
            let Some(request) = self.store.find(&link.call_id).await? else {
                continue;
            };
            let Some(session) = self.repo().find_session(&link.context_id).await? else {
                continue;
            };
            approvals.push(self.view_of(&request, &session, None).await?);
        }
        Ok(PendingApprovals { approvals })
    }

    pub async fn view(&self, owner: &UserId, call_id: &CallId) -> SessionsResult<ApprovalView> {
        let (request, session) = self.owned(owner, call_id).await?;
        self.view_of(&request, &session, None).await
    }

    pub async fn decide(
        &self,
        owner: &UserId,
        call_id: &CallId,
        decision: &ApprovalDecision,
        seen: Option<&str>,
    ) -> SessionsResult<ApprovalDecisionResponse> {
        let (request, session) = self.owned(owner, call_id).await?;
        let decider = self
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
        let mut tx = self.repo().pool().begin().await?;
        let locked = SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        if let Some(resolved) = ApprovalRepository::resolve_in(&mut tx, call_id, &verdict).await? {
            let response = recorded_response(&resolved, DecisionRecording::Recorded)?;
            let routed = self
                .apply_recorded_in_tx(&mut tx, context_id, &locked, &request, &response, owner)
                .await?;
            tx.commit().await?;
            if let Some(Routed::Handoff(handoff)) = routed {
                self.sessions.hand_off(handoff, false).await?;
            }
            return Ok(response);
        }
        tx.rollback().await?;
        let current = self
            .store
            .find(call_id)
            .await?
            .ok_or_else(|| SessionsError::ApprovalNotFound(call_id.clone()))?;
        if current.status != ApprovalStatus::Pending {
            return recorded_response(&current, DecisionRecording::AlreadyDecided);
        }
        if let Some(decided_at) = self.store.expire_one(call_id).await? {
            self.apply_timed_out(&session.context_id, call_id, decided_at)
                .await?;
            return Ok(expired_response(call_id, decided_at));
        }
        let settled = self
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
