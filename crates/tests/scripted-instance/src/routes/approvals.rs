//! The caller's pending approvals, one held call, and the decision on it.
//!
//! The first decision is recorded; a later one, or one on a call another
//! client decided first, receives the recorded outcome and changes nothing.
//! A decision after the call's expiry receives a timeout. Every decision a
//! client sends is recorded, feedback included, whatever it receives.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalDecisionRequest, ApprovalDecisionResponse, ApprovalOutcome,
    DecisionRecording, PendingApprovals,
};

use super::{refuse, session};
use crate::mobile::{ApprovalScript, RecordedDecision};
use crate::state::{InstanceState, lock};

fn not_found() -> Response {
    refuse(StatusCode::NOT_FOUND, "the instance holds no such approval")
}

pub(crate) async fn pending(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let now = Utc::now();
    let approvals = lock(&state.mobile)
        .approvals
        .values()
        .filter_map(|approval| match approval {
            ApprovalScript::Pending(view) if view.expires_at > now => Some(view.clone()),
            ApprovalScript::Pending(_) | ApprovalScript::DecidedElsewhere { .. } => None,
        })
        .collect();
    Json(PendingApprovals { approvals }).into_response()
}

pub(crate) async fn one(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Path(call_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let view = lock(&state.mobile)
        .approvals
        .get(&call_id)
        .map(|approval| approval.view().clone());
    view.map_or_else(not_found, |view| Json(view).into_response())
}

const fn outcome_of(decision: &ApprovalDecision) -> ApprovalOutcome {
    match decision {
        ApprovalDecision::Allow => ApprovalOutcome::Allowed,
        ApprovalDecision::AllowForSession => ApprovalOutcome::AllowedForSession,
        ApprovalDecision::Deny { .. } => ApprovalOutcome::Denied { feedback: None },
    }
}

pub(crate) async fn decide(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Path(call_id): Path<String>,
    Json(request): Json<ApprovalDecisionRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let now = Utc::now();
    let mut mobile = lock(&state.mobile);
    let Some(approval) = mobile.approvals.get(&call_id).cloned() else {
        return not_found();
    };
    let view = approval.view().clone();
    let response = match approval {
        ApprovalScript::DecidedElsewhere {
            outcome,
            decided_by,
            decided_at,
            ..
        } => ApprovalDecisionResponse {
            call_id: view.call_id.clone(),
            recording: DecisionRecording::AlreadyDecided,
            outcome,
            decided_by,
            decided_at,
        },
        ApprovalScript::Pending(_) if view.expires_at <= now => ApprovalDecisionResponse {
            call_id: view.call_id.clone(),
            recording: DecisionRecording::Expired,
            outcome: ApprovalOutcome::TimedOut,
            decided_by: None,
            decided_at: view.expires_at,
        },
        ApprovalScript::Pending(_) => {
            let outcome = match &request.decision {
                ApprovalDecision::Deny { feedback } => ApprovalOutcome::Denied {
                    feedback: feedback.clone(),
                },
                other => outcome_of(other),
            };
            let decided_by = Some(state.user.user_id.clone());
            mobile.approvals.insert(
                call_id,
                ApprovalScript::DecidedElsewhere {
                    view: view.clone(),
                    outcome: outcome.clone(),
                    decided_by: decided_by.clone(),
                    decided_at: now,
                },
            );
            ApprovalDecisionResponse {
                call_id: view.call_id.clone(),
                recording: DecisionRecording::Recorded,
                outcome,
                decided_by,
                decided_at: now,
            }
        },
    };
    mobile.decisions.push(RecordedDecision {
        call_id: view.call_id,
        decision: request.decision,
    });
    drop(mobile);
    Json(response).into_response()
}
