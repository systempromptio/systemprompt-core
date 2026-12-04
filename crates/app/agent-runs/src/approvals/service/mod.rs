//! [`ApprovalService`]: the owner's view of held calls, the request
//! notification and the timeout; [`ApprovalDecider`] adds the decision,
//! checked against governance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_extension::DynNotificationSink;
use systemprompt_governance::policy::{ApprovalRepository, ApprovalRequest, ApprovalStatus};
use systemprompt_identifiers::{CallId, UserId};
use systemprompt_models::sessions::{
    ApprovalDecisionResponse, ApprovalOutcome, ApprovalView, DecisionRecording, HeldTarget,
    PendingApprovals, PolicyWidening,
};
use systemprompt_users::UserRepository;

use super::repository::ApprovalLinkRepository;
use crate::sessions::service::summary_of;
use crate::sessions::{
    SessionRepository, SessionRow, SessionService, SessionsError, SessionsResult,
};

mod decider;
mod granted;
mod held;
mod settle;

pub use decider::ApprovalDecider;

pub const APPROVAL_REQUESTED_KIND: &str = "session.approval_requested";

#[derive(Clone)]
pub struct ApprovalService {
    sessions: SessionService,
    links: ApprovalLinkRepository,
    store: ApprovalRepository,
    users: Arc<UserRepository>,
    notifications: Option<DynNotificationSink>,
}

impl std::fmt::Debug for ApprovalService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApprovalService")
            .field("notifications", &self.notifications.is_some())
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
        }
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
        let target = self
            .links
            .find_held(&request.call_id)
            .await?
            .and_then(|held| match (held.mcp_server, held.mcp_tool) {
                (Some(server), Some(tool)) => Some(HeldTarget { server, tool }),
                _ => None,
            });
        Ok(ApprovalView {
            call_id: request.call_id.clone(),
            context_id: session.context_id.clone(),
            agent: summary.agent,
            mode: summary.mode,
            provenance: summary.provenance,
            tool: request.tool_name.as_str().to_owned(),
            target,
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
}
