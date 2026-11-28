//! The notifications feed and the calling device's push token.
//!
//! As core's route does, the push-token route names no device: the caller
//! proves which device it is with the device-fingerprint header, and each
//! fingerprint holds at most one live token, a later registration replacing
//! the earlier one.

use std::sync::Arc;

use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use systemprompt_identifiers::DeviceId;
use systemprompt_identifiers::headers::DEVICE_FINGERPRINT;
use systemprompt_models::notifications::{
    Notification, NotificationPage, PushTokenRegistration, PushTokenRevocation,
    RegisterPushTokenRequest,
};

use super::{refuse_as, session};
use crate::mobile::LivePushToken;
use crate::state::{InstanceState, lock};

const NOT_ENROLLED: &str = "device_not_enrolled";
const DEVICE_PREFIX: &str = "scripted-device-";

fn fingerprint(headers: &HeaderMap) -> Result<(String, DeviceId), Response> {
    headers
        .get(DEVICE_FINGERPRINT)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| {
            let device = DeviceId::try_new(format!("{DEVICE_PREFIX}{value}")).ok()?;
            (!value.is_empty()).then(|| (value.to_owned(), device))
        })
        .ok_or_else(|| {
            refuse_as(
                StatusCode::FORBIDDEN,
                Some(NOT_ENROLLED),
                "the device-fingerprint header names no enrolled device",
            )
        })
}

pub(crate) async fn feed(State(state): State<Arc<InstanceState>>, headers: HeaderMap) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut notifications: Vec<Notification> = lock(&state.mobile).notifications.clone();
    notifications.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let unread = notifications
        .iter()
        .filter(|notification| notification.read_at.is_none())
        .count();
    Json(NotificationPage {
        notifications,
        next_cursor: None,
        unread: i64::try_from(unread).unwrap_or(i64::MAX),
        unread_capped: false,
    })
    .into_response()
}

pub(crate) async fn register(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Json(request): Json<RegisterPushTokenRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let (fingerprint, device_id) = match fingerprint(&headers) {
        Ok(held) => held,
        Err(refused) => return refused,
    };
    let live = LivePushToken {
        device_id,
        provider: request.provider,
        token: request.token,
        registered_at: Utc::now(),
    };
    let registration = PushTokenRegistration {
        device_id: live.device_id.clone(),
        provider: live.provider,
        registered_at: live.registered_at,
    };
    lock(&state.mobile).push_tokens.insert(fingerprint, live);
    Json(registration).into_response()
}

pub(crate) async fn revoke(State(state): State<Arc<InstanceState>>, headers: HeaderMap) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let (fingerprint, device_id) = match fingerprint(&headers) {
        Ok(held) => held,
        Err(refused) => return refused,
    };
    let revoked = lock(&state.mobile).push_tokens.remove(&fingerprint).is_some();
    Json(PushTokenRevocation {
        device_id,
        revoked,
    })
    .into_response()
}
