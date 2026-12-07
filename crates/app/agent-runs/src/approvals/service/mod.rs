//! [`ApprovalService`]: the owner's view of held calls, the request
//! notification, the timeout and the hold of a caller with no session;
//! [`ApprovalDecider`] adds the decision, checked against governance and
//! sealed with the [`DecisionSealer`].
//!
//! A held call is its requester's alone: the owner of the session that holds
//! it, or for a held call no session holds, the user whose call was held. No
//! one else sees or decides it, an administrator included. A held call no
//! session holds is listed and shown to its requester with no session.
//!
//! The owner's approval default is the users member's, read through the
//! service's user repository ([`ApprovalService::approval_default`]).
//!
//! Decisions are timed, and an allow's window is checked, by the service's
//! [`DecisionClock`], the wall clock unless the composition root gives
//! another.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_extension::DynNotificationSink;
use systemprompt_governance::policy::{ApprovalRepository, ApprovalRequest, ApprovalStatus};
use systemprompt_identifiers::{CallId, UserId};
use systemprompt_models::sessions::{
    ApprovalDecisionResponse, ApprovalOutcome, ApprovalSession, ApprovalView, DecisionRecording,
    PendingApprovals, PolicyWidening,
};
use systemprompt_traits::ApprovalDefault;
use systemprompt_users::UserRepository;

use super::repository::ApprovalLinkRepository;
use crate::sessions::service::summary_of;
use crate::sessions::{
    SessionRepository, SessionRow, SessionService, SessionsError, SessionsResult,
};
use granted::{SessionAllow, held_target, session_allow};

mod decider;
mod direct;
mod granted;
mod held;
mod proposal;
mod seal;
mod settle;

pub use decider::ApprovalDecider;
pub use proposal::{PROPOSAL_RULE, ProposalHold, ProposalHoldError};
pub use seal::DecisionSealer;

pub const APPROVAL_REQUESTED_KIND: &str = "session.approval_requested";

/// The clock a decision is timed by and an allow's window is checked against.
pub type DecisionClock = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

#[derive(Clone)]
pub struct ApprovalService {
    sessions: SessionService,
    links: ApprovalLinkRepository,
    store: ApprovalRepository,
    users: Arc<UserRepository>,
    notifications: Option<DynNotificationSink>,
    sealer: DecisionSealer,
    clock: DecisionClock,
}

impl std::fmt::Debug for ApprovalService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApprovalService")
            .field("notifications", &self.notifications.is_some())
            .field("sealer", &self.sealer)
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
        applied: None,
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
        applied: None,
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
            sealer: DecisionSealer::withheld(),
            clock: Arc::new(Utc::now),
        }
    }

    #[must_use]
    pub fn sealing_with(mut self, sealer: DecisionSealer) -> Self {
        self.sealer = sealer;
        self
    }

    #[must_use]
    pub fn deciding_at(mut self, clock: DecisionClock) -> Self {
        self.clock = clock;
        self
    }

    fn now(&self) -> DateTime<Utc> {
        (self.clock)()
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
    ) -> SessionsResult<(ApprovalRequest, Option<SessionRow>)> {
        let (request, session) = self.held(call_id).await?;
        let session_owner = session
            .as_ref()
            .map_or(&request.requested_by, |session| &session.user_id);
        if session_owner != owner || request.requested_by != *owner {
            return Err(SessionsError::ApprovalNotFound(call_id.clone()));
        }
        Ok((request, session))
    }

    async fn held(
        &self,
        call_id: &CallId,
    ) -> SessionsResult<(ApprovalRequest, Option<SessionRow>)> {
        let missing = || SessionsError::ApprovalNotFound(call_id.clone());
        let request = self.store.find(call_id).await?.ok_or_else(missing)?;
        let Some(context_id) = self.links.find_session_of(call_id).await? else {
            return Ok((request, None));
        };
        let session = self
            .repo()
            .find_session(&context_id)
            .await?
            .ok_or_else(missing)?;
        Ok((request, Some(session)))
    }

    async fn view_of(
        &self,
        request: &ApprovalRequest,
        session: Option<&SessionRow>,
        widening: Option<PolicyWidening>,
    ) -> SessionsResult<ApprovalView> {
        let (held_by, widening) = match session {
            Some(session) => {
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
                let held_by = ApprovalSession {
                    context_id: session.context_id.clone(),
                    agent: summary.agent,
                    mode: summary.mode,
                    provenance: summary.provenance,
                };
                (Some(held_by), widening)
            },
            None => (None, widening),
        };
        let target = self
            .links
            .find_held(&request.call_id)
            .await?
            .as_ref()
            .and_then(held_target);
        let offers = session_allow(session, request, target.as_ref())? == SessionAllow::Granted;
        let proposal = proposal::recorded_proposal(request, target.as_ref());
        Ok(ApprovalView {
            call_id: request.call_id.clone(),
            session: held_by,
            tool: request.tool_name.as_str().to_owned(),
            target,
            summary: self.sessions.redaction().summary(&request.arguments),
            input_hash: request.args_digest.clone(),
            session_allow: offers,
            widening,
            rule: Some(request.rule.clone()).filter(|rule| !rule.is_empty()),
            proposal,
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
            let session = match &link.context_id {
                Some(context_id) => match self.repo().find_session(context_id).await? {
                    Some(session) => Some(session),
                    None => continue,
                },
                None => None,
            };
            approvals.push(self.view_of(&request, session.as_ref(), None).await?);
        }
        Ok(PendingApprovals { approvals })
    }

    pub async fn view(&self, owner: &UserId, call_id: &CallId) -> SessionsResult<ApprovalView> {
        let (request, session) = self.owned(owner, call_id).await?;
        self.view_of(&request, session.as_ref(), None).await
    }

    pub async fn approval_default(&self, owner: &UserId) -> SessionsResult<ApprovalDefault> {
        self.users
            .approval_default(owner)
            .await
            .map_err(SessionsError::ApprovalDefault)
    }
}
