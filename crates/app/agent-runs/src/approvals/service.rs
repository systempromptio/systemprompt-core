//! [`ApprovalService`]: the owner's view of held calls, the decision, the
//! request notification and the timeout.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use systemprompt_extension::DynNotificationSink;
use systemprompt_governance::policy::{
    ApprovalRepository, ApprovalRequest, ApprovalStatus, ApprovalVerdict,
};
use systemprompt_identifiers::{AgentName, CallId, ContextId, UserId};
use systemprompt_models::notifications::{
    APPROVAL_SUBJECT, Attention, NotificationEvent, NotificationKind, SESSION_SUBJECT, SubjectRef,
};
use systemprompt_models::sessions::{
    ApprovalDecidedPayload, ApprovalDecision, ApprovalDecisionResponse, ApprovalOutcome,
    ApprovalRequestedPayload, ApprovalView, DecisionRecording, DeviceControl, PendingApprovals,
    PolicyWidening, RecordedDecision, SessionCustomEvent,
};
use systemprompt_users::UserRepository;

use super::policy::DecisionPolicy;
use super::repository::{ApprovalLinkRepository, SessionLink};
use crate::sessions::repository::records::LockedRecord;
use crate::sessions::service::{Routed, state_str, summary_of};
use crate::sessions::{
    SessionRepository, SessionRow, SessionService, SessionsError, SessionsResult,
};
use systemprompt_models::sessions::SessionState;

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
            widening,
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
    ) -> SessionsResult<ApprovalDecisionResponse> {
        let (request, session) = self.owned(owner, call_id).await?;
        let decider = self
            .users
            .find_by_id(owner)
            .await
            .map_err(SessionsError::Decider)?;
        if !matches!(decision, ApprovalDecision::Deny { .. })
            && let Some(policy) = &self.policy
        {
            let roles = decider
                .as_ref()
                .map_or(&[][..], |user| user.roles.as_slice());
            if let Some(reason) = policy.denial(&request, owner, roles) {
                return Err(SessionsError::PolicyDenies {
                    call_id: call_id.clone(),
                    reason,
                });
            }
        }
        let username = decider.map_or_else(|| owner.as_str().to_owned(), |user| user.name);
        let (status, note) = match decision {
            ApprovalDecision::Allow => (ApprovalStatus::Approved, None),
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

    #[expect(
        clippy::too_many_arguments,
        reason = "one step of the decision transaction: the connection, the locked record and the decision's parts are each a distinct input"
    )]
    async fn apply_recorded_in_tx(
        &self,
        conn: &mut PgConnection,
        context_id: &ContextId,
        locked: &LockedRecord,
        request: &ApprovalRequest,
        response: &ApprovalDecisionResponse,
        decider: &UserId,
    ) -> SessionsResult<Option<Routed>> {
        let Some(decision) = RecordedDecision::from_recorded(response) else {
            return Ok(None);
        };
        if response.outcome == ApprovalOutcome::AllowedForSession {
            SessionRepository::insert_grant(conn, context_id, request.tool_name.as_str(), decider)
                .await?;
        }
        let event = SessionCustomEvent::ApprovalDecided(ApprovalDecidedPayload {
            call_id: response.call_id.clone(),
            outcome: response.outcome.clone(),
            decided_by: response.decided_by.clone(),
            decided_at: response.decided_at,
        });
        let routed = self
            .settle_in_tx(conn, context_id, locked, &event, decision, Some(decider))
            .await?;
        Ok(Some(routed))
    }

    async fn apply_timed_out(
        &self,
        context_id: &ContextId,
        call_id: &CallId,
        decided_at: DateTime<Utc>,
    ) -> SessionsResult<()> {
        let mut tx = self.repo().pool().begin().await?;
        let Some(locked) = SessionRepository::lock_record(&mut tx, context_id).await? else {
            return Ok(());
        };
        let decided = SessionCustomEvent::ApprovalDecided(ApprovalDecidedPayload {
            call_id: call_id.clone(),
            outcome: ApprovalOutcome::TimedOut,
            decided_by: None,
            decided_at,
        });
        let routed = self
            .settle_in_tx(
                &mut tx,
                context_id,
                &locked,
                &decided,
                RecordedDecision::timed_out(call_id.clone()),
                None,
            )
            .await?;
        tx.commit().await?;
        if let Routed::Handoff(handoff) = routed {
            self.sessions.hand_off(handoff, false).await?;
        }
        Ok(())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one step of the decision transaction: the connection, the locked record and the decision's parts are each a distinct input"
    )]
    async fn settle_in_tx(
        &self,
        conn: &mut PgConnection,
        context_id: &ContextId,
        locked: &LockedRecord,
        decided: &SessionCustomEvent,
        decision: RecordedDecision,
        sent_by: Option<&UserId>,
    ) -> SessionsResult<Routed> {
        self.sessions
            .append_custom_in_tx(conn, context_id, locked, decided)
            .await?;
        let routed = self
            .sessions
            .route_in_tx(
                conn,
                context_id,
                locked,
                DeviceControl::from(decision),
                sent_by,
            )
            .await?;
        SessionRepository::update_resumed_when_answered(conn, context_id).await?;
        Ok(routed)
    }

    pub async fn record_requested(
        &self,
        context_id: &ContextId,
        call_id: &CallId,
        widening: Option<PolicyWidening>,
    ) -> SessionsResult<ApprovalView> {
        let request = self
            .store
            .find(call_id)
            .await?
            .ok_or_else(|| SessionsError::ApprovalNotFound(call_id.clone()))?;
        let session = self
            .repo()
            .find_session(context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        let view = self.view_of(&request, &session, widening).await?;
        let mut tx = self.repo().pool().begin().await?;
        let locked = SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        let link =
            if ApprovalRepository::update_context_in(&mut tx, call_id, context_id, &locked.user_id)
                .await?
            {
                SessionLink::Linked
            } else {
                match ApprovalRepository::find_context_in(&mut tx, call_id).await? {
                    Some(held) if held == *context_id => SessionLink::Already,
                    Some(_) | None => SessionLink::HeldElsewhere,
                }
            };
        if link == SessionLink::HeldElsewhere {
            tx.rollback().await?;
            return Err(SessionsError::ApprovalHeldElsewhere(call_id.clone()));
        }
        if link == SessionLink::Linked {
            let requested = SessionCustomEvent::ApprovalRequested(ApprovalRequestedPayload {
                approval: view.clone(),
            });
            self.sessions
                .append_custom_in_tx(&mut tx, context_id, &locked, &requested)
                .await?;
            SessionRepository::update_state(
                &mut tx,
                context_id,
                state_str(SessionState::AwaitingApproval),
            )
            .await?;
            self.notify_requested(&mut tx, &locked.user_id, &view.agent, call_id, context_id)
                .await?;
        }
        tx.commit().await?;
        Ok(view)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one step of the decision transaction: the connection, the locked record and the decision's parts are each a distinct input"
    )]
    async fn notify_requested(
        &self,
        conn: &mut PgConnection,
        owner: &UserId,
        agent: &AgentName,
        call_id: &CallId,
        context_id: &ContextId,
    ) -> SessionsResult<()> {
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
        .with_via_agent(agent.clone())
        .with_subject(SubjectRef::new(APPROVAL_SUBJECT, call_id.as_str()))
        .with_subject(SubjectRef::new(SESSION_SUBJECT, context_id.as_str()))
        .with_direct_recipient(owner.clone(), Some(Attention::Human))
        .with_sender_attention(Attention::Human);
        sink.emit(conn, &event).await?;
        Ok(())
    }

    pub async fn expire_due(&self, limit: i64) -> SessionsResult<usize> {
        let expired = self.store.expire_due(limit).await?;
        for approval in &expired {
            if let Some(context_id) = self.links.find_session_of(&approval.call_id).await? {
                self.apply_timed_out(&context_id, &approval.call_id, approval.decided_at)
                    .await?;
            }
        }
        Ok(expired.len())
    }
}
