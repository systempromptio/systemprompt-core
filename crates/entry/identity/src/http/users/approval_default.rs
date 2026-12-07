//! The caller's own approval default: read it, set it.
//!
//! The body is `{"approval_default": "follow_rules" | "ask_every_time"}` both
//! ways; a person with no stored value reads `follow_rules`. The subject is
//! always the authenticated caller: nothing in the path, the query or the body
//! names a user, and a body with any other key or value is refused with 400.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, State};
use serde::{Deserialize, Serialize};
use systemprompt_extension::router::ApiHttpError;
use systemprompt_models::RequestContext;
use systemprompt_models::api::ApiError;
use systemprompt_traits::ApprovalDefault;

use super::SessionsState;

const INVALID_BODY: &str = "the body must be {\"approval_default\": \"follow_rules\"} or {\"approval_default\": \"ask_every_time\"}";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalDefaultBody {
    pub approval_default: ApprovalDefault,
}

pub async fn get_mine(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
) -> Result<Json<ApprovalDefaultBody>, ApiHttpError> {
    match state.users.approval_default(req_ctx.user_id()).await {
        Ok(approval_default) => Ok(Json(ApprovalDefaultBody { approval_default })),
        Err(e) => Err(ApiError::internal("Failed to read the approval default", e).into()),
    }
}

pub async fn set_mine(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    body: Result<Json<ApprovalDefaultBody>, JsonRejection>,
) -> Result<Json<ApprovalDefaultBody>, ApiHttpError> {
    let Ok(Json(body)) = body else {
        return Err(ApiHttpError::bad_request(INVALID_BODY));
    };
    match state
        .users
        .set_approval_default(req_ctx.user_id(), body.approval_default)
        .await
    {
        Ok(approval_default) => Ok(Json(ApprovalDefaultBody { approval_default })),
        Err(e) => Err(ApiError::internal("Failed to set the approval default", e).into()),
    }
}
