//! The caller's pending approvals, one held call, and the decision on it.
//!
//! The first decision is recorded; a later one, or one on a call another
//! client decided first, receives the recorded outcome and changes nothing.
//! A decision after the call's expiry receives a timeout. A call scripted as
//! refused by policy answers an allow with `403` `approval_policy_denied`;
//! one scripted to drop breaks every decision's connection mid-answer. Every
//! decision a client sends is recorded, feedback included, whatever it
//! receives.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::Utc;
use futures_util::stream;
use systemprompt_models::sessions::{
    APPROVAL_POLICY_DENIED, ApprovalDecision, ApprovalDecisionRequest, ApprovalDecisionResponse,
    ApprovalOutcome, DecisionRecording, PendingApprovals,
};

use super::{refuse_as, session, unscripted};
use crate::mobile::{ApprovalScript, ReceivedDecision};
use crate::state::{Admitted, InstanceState, lock};

const APPROVAL: &str = "approval";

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
        .filter(|approval| approval.is_waiting() && approval.view().expires_at > now)
        .map(|approval| approval.view().clone())
        .collect();
    Json(PendingApprovals { approvals }).into_response()
}

pub(crate) async fn one(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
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
    view.map_or_else(
        || unscripted(&state, &admitted, APPROVAL, &call_id),
        |view| Json(view).into_response(),
    )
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
    Extension(admitted): Extension<Admitted>,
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
        drop(mobile);
        return unscripted(&state, &admitted, APPROVAL, &call_id);
    };
    let view = approval.view().clone();
    let refused = match &approval {
        ApprovalScript::RefusedByPolicy { .. } => {
            !matches!(request.decision, ApprovalDecision::Deny { .. })
        },
        ApprovalScript::DecisionDrops { .. } => true,
        ApprovalScript::Pending { .. } | ApprovalScript::DecidedElsewhere { .. } => false,
    };
    if refused {
        mobile.decisions.push(ReceivedDecision {
            call_id: view.call_id,
            decision: request.decision,
        });
        drop(mobile);
        return match approval {
            ApprovalScript::DecisionDrops { .. } => dropped(),
            ApprovalScript::RefusedByPolicy { .. }
            | ApprovalScript::Pending { .. }
            | ApprovalScript::DecidedElsewhere { .. } => refuse_as(
                StatusCode::FORBIDDEN,
                Some(APPROVAL_POLICY_DENIED),
                "the instance's policy does not let a person allow this call",
            ),
        };
    }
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
            decided_by_name: None,
            decided_at,
            applied: None,
        },
        ApprovalScript::Pending { .. }
        | ApprovalScript::RefusedByPolicy { .. }
        | ApprovalScript::DecisionDrops { .. }
            if view.expires_at <= now =>
        {
            ApprovalDecisionResponse {
                call_id: view.call_id.clone(),
                recording: DecisionRecording::Expired,
                outcome: ApprovalOutcome::TimedOut,
                decided_by: None,
                decided_by_name: None,
                decided_at: view.expires_at,
                applied: None,
            }
        },
        ApprovalScript::Pending { .. }
        | ApprovalScript::RefusedByPolicy { .. }
        | ApprovalScript::DecisionDrops { .. } => {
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
                decided_by_name: None,
                decided_at: now,
                applied: None,
            }
        },
    };
    mobile.decisions.push(ReceivedDecision {
        call_id: view.call_id,
        decision: request.decision,
    });
    drop(mobile);
    Json(response).into_response()
}

/// A `200` whose body fails before its first byte, so the connection breaks
/// mid-answer and the client reads a transport fault.
fn dropped() -> Response {
    let broken = stream::once(async {
        Err::<axum::body::Bytes, std::io::Error>(std::io::Error::other(
            "the scripted decision drops its connection",
        ))
    });
    Response::new(Body::from_stream(broken))
}
