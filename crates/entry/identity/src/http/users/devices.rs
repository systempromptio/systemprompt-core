//! The caller's own enrolled devices: list them and revoke one.
//!
//! A device row carries its id, label and enrolment time; its fingerprint and
//! any push token are never serialised. Revoking a device that is not the
//! caller's, already revoked or unknown answers the same 404.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::Serialize;
use systemprompt_extension::router::ApiHttpError;
use systemprompt_identifiers::DeviceCertId;
use systemprompt_models::RequestContext;
use systemprompt_models::api::ApiError;
use systemprompt_users::UserDeviceCert;

use super::SessionsState;

const DEVICE_NOT_FOUND: &str = "Device not found";

#[derive(Debug, Clone, Serialize)]
pub struct MyDevice {
    pub id: DeviceCertId,
    pub label: String,
    pub created_at: Option<DateTime<Utc>>,
}

impl From<UserDeviceCert> for MyDevice {
    fn from(device: UserDeviceCert) -> Self {
        Self {
            id: device.id,
            label: device.label,
            created_at: device.enrolled_at,
        }
    }
}

pub async fn list_mine(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
) -> Result<Json<Vec<MyDevice>>, ApiHttpError> {
    let devices = match state.devices.list_for_user(req_ctx.user_id()).await {
        Ok(value) => value,
        Err(e) => return Err(ApiError::internal("Failed to list devices", e).into()),
    };
    Ok(Json(
        devices
            .into_iter()
            .filter(UserDeviceCert::is_active)
            .map(MyDevice::from)
            .collect(),
    ))
}

pub async fn remove_mine(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiHttpError> {
    let revoked = match state
        .devices
        .revoke(&DeviceCertId::new(id), req_ctx.user_id())
        .await
    {
        Ok(value) => value,
        Err(e) => return Err(ApiError::internal("Failed to revoke device", e).into()),
    };
    if revoked {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiHttpError::not_found(DEVICE_NOT_FOUND))
    }
}
