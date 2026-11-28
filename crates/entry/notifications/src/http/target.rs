//! What one of the caller's notifications opens: the session, held call or
//! document its subjects name. An app opened from a push, which carries only
//! the notification id, reads this to go to it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use systemprompt_identifiers::NotificationId;
use systemprompt_models::RequestContext;
use systemprompt_models::notifications::NotificationTarget;

use super::{NotificationsHttpError, NotificationsState};

pub(super) async fn target(
    State(state): State<NotificationsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Path(id): Path<String>,
) -> Result<Json<NotificationTarget>, NotificationsHttpError> {
    let id = NotificationId::try_new(id)?;
    Ok(Json(state.service.target(req_ctx.user_id(), &id).await?))
}
