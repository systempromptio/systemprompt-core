//! Settling a held call: applying a recorded decision or a timeout inside
//! the decision transaction, recording a new request and notifying its
//! owner, and expiring the requests whose deadline passed.
//!
//! The owner notice names the held call and, when a session holds it, that
//! session; it carries nothing the owner's approval view does not show. Every
//! settlement (a recorded decision, a timeout, an expiry, with or without a
//! session) marks the owner's unread notices about the held call read in the
//! transaction that settles it, or right after the expiry for a held call no
//! session holds.
//!
//! An allow for the session writes a tool grant only for a held call with no
//! managed MCP target: a held call with one is its own standing grant, bound
//! to its server and tool as two fields, so no grant keyed by its governed
//! name exists to answer another call.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use systemprompt_extension::DynNotificationSink;
use systemprompt_governance::policy::{ApprovalRepository, ApprovalRequest};
use systemprompt_identifiers::{AgentName, CallId, ContextId, UserId};
use systemprompt_models::notifications::{
    APPROVAL_SUBJECT, Attention, NotificationEvent, NotificationKind, SESSION_SUBJECT, SubjectRef,
};
use systemprompt_models::sessions::{
    ApprovalDecidedPayload, ApprovalDecisionResponse, ApprovalOutcome, ApprovalRequestedPayload,
    ApprovalView, DeviceControl, PolicyWidening, RecordedDecision, SessionCustomEvent,
};

use super::super::repository::SessionLink;
use super::{APPROVAL_REQUESTED_KIND, ApprovalService};
use crate::sessions::repository::records::LockedRecord;
use crate::sessions::service::{Routed, state_str};
use crate::sessions::{SessionRepository, SessionsError, SessionsResult};
use systemprompt_models::sessions::SessionState;

pub(super) struct HeldNotice<'a> {
    pub(super) owner: &'a UserId,
    pub(super) call_id: &'a CallId,
    pub(super) session: Option<(&'a ContextId, &'a AgentName)>,
}

impl ApprovalService {
    #[expect(
        clippy::too_many_arguments,
        reason = "one step of the decision transaction: the connection, the locked record and the decision's parts are each a distinct input"
    )]
    pub(super) async fn apply_recorded_in_tx(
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
        let decision = decision.bound_to(request.args_digest.clone());
        if response.outcome == ApprovalOutcome::AllowedForSession
            && self.targeted(&request.call_id).await? == Some(false)
        {
            SessionRepository::insert_grant(conn, context_id, request.tool_name.as_str(), decider)
                .await?;
        }
        let event = SessionCustomEvent::ApprovalDecided(ApprovalDecidedPayload {
            call_id: response.call_id.clone(),
            outcome: response.outcome.clone(),
            decided_by: response.decided_by.clone(),
            decided_by_name: response.decided_by_name.clone(),
            decided_at: response.decided_at,
        });
        let routed = self
            .settle_in_tx(conn, context_id, locked, &event, decision, Some(decider))
            .await?;
        self.settle_notice(conn, &locked.user_id, &request.call_id)
            .await?;
        Ok(Some(routed))
    }

    async fn targeted(&self, call_id: &CallId) -> SessionsResult<Option<bool>> {
        Ok(self
            .links
            .find_held(call_id)
            .await?
            .map(|held| held.mcp_server.is_some() || held.mcp_tool.is_some()))
    }

    pub(super) async fn apply_timed_out(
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
            decided_by_name: None,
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
        self.settle_notice(&mut tx, &locked.user_id, call_id)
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
    pub(super) async fn settle_in_tx(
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
        let view = self.view_of(&request, Some(&session), widening).await?;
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
            let requested =
                SessionCustomEvent::ApprovalRequested(Box::new(ApprovalRequestedPayload {
                    approval: view.clone(),
                }));
            self.sessions
                .append_custom_in_tx(&mut tx, context_id, &locked, &requested)
                .await?;
            SessionRepository::update_state(
                &mut tx,
                context_id,
                state_str(SessionState::AwaitingApproval),
            )
            .await?;
            let notice = HeldNotice {
                owner: &locked.user_id,
                call_id,
                session: Some((context_id, &session.agent_name)),
            };
            self.notify_requested(&mut tx, &notice).await?;
        }
        tx.commit().await?;
        Ok(view)
    }

    fn sink(&self) -> Option<&DynNotificationSink> {
        self.notifications
            .as_ref()
            .filter(|sink| sink.is_available())
    }

    pub(super) async fn notify_requested(
        &self,
        conn: &mut PgConnection,
        notice: &HeldNotice<'_>,
    ) -> SessionsResult<()> {
        let Some(sink) = self.sink() else {
            tracing::debug!(call_id = %notice.call_id, "notifications unavailable; approval not notified");
            return Ok(());
        };
        let mut event = NotificationEvent::new(
            NotificationKind::new(APPROVAL_REQUESTED_KIND)?,
            notice.owner.clone(),
            Utc::now(),
        )
        .with_actor_is_system(true)
        .with_subject(SubjectRef::new(APPROVAL_SUBJECT, notice.call_id.as_str()));
        if let Some((context_id, agent)) = notice.session {
            event = event
                .with_via_agent(agent.clone())
                .with_subject(SubjectRef::new(SESSION_SUBJECT, context_id.as_str()));
        }
        let event = event
            .with_direct_recipient(notice.owner.clone(), Some(Attention::Human))
            .with_sender_attention(Attention::Human);
        sink.emit(conn, &event).await?;
        Ok(())
    }

    pub(super) async fn settle_notice(
        &self,
        conn: &mut PgConnection,
        owner: &UserId,
        call_id: &CallId,
    ) -> SessionsResult<()> {
        let Some(sink) = self.sink() else {
            return Ok(());
        };
        sink.settle_subject(
            conn,
            owner,
            &SubjectRef::new(APPROVAL_SUBJECT, call_id.as_str()),
        )
        .await?;
        Ok(())
    }

    pub(super) async fn settle_sessionless_notice(&self, call_id: &CallId) -> SessionsResult<()> {
        let Some(held) = self.links.find_held(call_id).await? else {
            return Ok(());
        };
        let mut conn = self.repo().pool().acquire().await?;
        self.settle_notice(&mut *conn, &held.requested_by, call_id)
            .await
    }

    pub async fn expire_due(&self, limit: i64) -> SessionsResult<usize> {
        let expired = self.store.expire_due(limit).await?;
        for approval in &expired {
            match self.links.find_session_of(&approval.call_id).await? {
                Some(context_id) => {
                    self.apply_timed_out(&context_id, &approval.call_id, approval.decided_at)
                        .await?;
                },
                None => self.settle_sessionless_notice(&approval.call_id).await?,
            }
        }
        Ok(expired.len())
    }
}
