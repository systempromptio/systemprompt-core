//! The handlers of `/api/v1/approvals`: the caller's pending held calls, one
//! held call, and the decision.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::{Extension, Json};
use systemprompt_identifiers::CallId;
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::ApprovalDecisionRequest;

use super::SessionsState;
use super::caller::{a_person, not_a_role};
use super::error::SessionsHttpError;

pub(super) async fn list_pending(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    not_a_role(&req_ctx)?;
    Ok(Json(
        state.decider.approvals().pending(req_ctx.user_id()).await?,
    ))
}

pub(super) async fn get_approval(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(call_id): Path<String>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    not_a_role(&req_ctx)?;
    let call_id = CallId::new(call_id);
    Ok(Json(
        state
            .decider
            .approvals()
            .view(req_ctx.user_id(), &call_id)
            .await?,
    ))
}

pub(super) async fn decide(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(call_id): Path<String>,
    Json(body): Json<ApprovalDecisionRequest>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "decide a held call")?;
    let call_id = CallId::new(call_id);
    let response = state
        .decider
        .decide(
            req_ctx.user_id(),
            &call_id,
            &body.decision,
            body.input_hash.as_deref(),
        )
        .await?;
    Ok(Json(response))
}
