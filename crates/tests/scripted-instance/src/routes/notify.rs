//! The notifications feed, marking notifications read and seen, and the
//! calling device's push token.
//!
//! The feed, mark read and the seen receipt are served on both the API and
//! the bridge routes. The feed is newest first and paged as core's is: at
//! most `limit` notifications, and a `next_cursor` naming the last one
//! handed out that, sent back as `since`, continues with the older ones. A
//! read stamps `read_at` on the named notifications, or on all of them, and
//! answers the ids it changed with the unread count after it. A seen receipt
//! answers how many of the named notifications it newly recorded. A script
//! can refuse every mark read (`403`, [`MARK_READ_REFUSED`]) and fail every
//! push registration (`503`, [`PUSH_REGISTRATION_FAILED`]); neither changes
//! anything.
//!
//! A notification's target is what its subjects name, as core's route
//! answers it ([`NotificationTarget::of`]): an unknown notification is 404
//! `notification_not_found`, one that names nothing to open 404
//! [`NO_TARGET_ERROR_KEY`].
//!
//! As core's route does, the push-token route names no device: the caller
//! proves which device it is with the device-fingerprint header, and each
//! fingerprint holds at most one live token, a later registration replacing
//! the earlier one.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use systemprompt_identifiers::headers::DEVICE_FINGERPRINT;
use systemprompt_identifiers::{DeviceId, NotificationId};
use systemprompt_models::api::KeysetCursor;
use systemprompt_models::notifications::feed::SeenAnswer;
use systemprompt_models::notifications::{
    FeedQuery, MarkRead, MarkReadOutcome, MarkSeen, NO_TARGET_ERROR_KEY, Notification,
    NotificationPage, NotificationTarget, PushTokenRegistration, PushTokenRevocation,
    RegisterPushTokenRequest,
};

use super::{refuse_as, session};
use crate::mobile::LivePushToken;
use crate::state::{InstanceState, lock};

const NOT_ENROLLED: &str = "device_not_enrolled";
const NOT_FOUND: &str = "notification_not_found";
const DEVICE_PREFIX: &str = "scripted-device-";
const MARK_READ_REFUSED: &str = "mark_read_refused";
const PUSH_REGISTRATION_FAILED: &str = "push_registration_failed";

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

pub(crate) async fn feed(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Query(query): Query<FeedQuery>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut all: Vec<Notification> = lock(&state.mobile).notifications.clone();
    all.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.id.as_str().cmp(a.id.as_str()))
    });
    let unread = unread(&all);
    let after = query.since.map(|since| (since.at, since.id.to_string()));
    let older: Vec<Notification> = all
        .into_iter()
        .filter(|notification| {
            after.as_ref().is_none_or(|(at, id)| {
                (notification.created_at, notification.id.as_str()) < (*at, id.as_str())
            })
        })
        .collect();
    let limit = usize::try_from(query.limit.max(1)).unwrap_or(usize::MAX);
    let more = older.len() > limit;
    let notifications: Vec<Notification> = older.into_iter().take(limit).collect();
    let next_cursor = if more {
        notifications.last().and_then(|last| {
            last.id
                .as_str()
                .parse()
                .ok()
                .map(|id| KeysetCursor::new(last.created_at, id))
        })
    } else {
        None
    };
    Json(NotificationPage {
        notifications,
        next_cursor,
        unread,
        unread_capped: false,
    })
    .into_response()
}

fn unread(notifications: &[Notification]) -> i64 {
    let count = notifications
        .iter()
        .filter(|notification| notification.read_at.is_none())
        .count();
    i64::try_from(count).unwrap_or(i64::MAX)
}

pub(crate) async fn mark_read(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Json(request): Json<MarkRead>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let now = Utc::now();
    let mut mobile = lock(&state.mobile);
    if mobile.refuse_mark_read {
        drop(mobile);
        return refuse_as(
            StatusCode::FORBIDDEN,
            Some(MARK_READ_REFUSED),
            "the script refuses every mark read",
        );
    }
    let mut ids = Vec::new();
    for notification in &mut mobile.notifications {
        let named = request.all || request.ids.contains(&notification.id);
        if named && notification.read_at.is_none() {
            notification.read_at = Some(now);
            ids.push(notification.id.clone());
        }
    }
    let unread = unread(&mobile.notifications);
    drop(mobile);
    Json(MarkReadOutcome { ids, unread }).into_response()
}

pub(crate) async fn mark_seen(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Json(request): Json<MarkSeen>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut mobile = lock(&state.mobile);
    let mut seen = 0_u64;
    for id in request.ids {
        let held = mobile.notifications.iter().any(|n| n.id == id);
        if held && !mobile.seen.contains(&id) {
            mobile.seen.push(id);
            seen += 1;
        }
    }
    drop(mobile);
    Json(SeenAnswer { seen }).into_response()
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
    if lock(&state.mobile).refuse_push_registration {
        return refuse_as(
            StatusCode::SERVICE_UNAVAILABLE,
            Some(PUSH_REGISTRATION_FAILED),
            "the script fails every push registration",
        );
    }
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

pub(crate) async fn revoke(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let (fingerprint, device_id) = match fingerprint(&headers) {
        Ok(held) => held,
        Err(refused) => return refused,
    };
    let revoked = lock(&state.mobile)
        .push_tokens
        .remove(&fingerprint)
        .is_some();
    Json(PushTokenRevocation { device_id, revoked }).into_response()
}

pub(crate) async fn target(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let unknown = || {
        refuse_as(
            StatusCode::NOT_FOUND,
            Some(NOT_FOUND),
            "the instance holds no such notification",
        )
    };
    let Ok(id) = NotificationId::try_new(id) else {
        return unknown();
    };
    let subjects = lock(&state.mobile)
        .notifications
        .iter()
        .find(|notification| notification.id == id)
        .map(|notification| notification.subjects.clone());
    let Some(subjects) = subjects else {
        return unknown();
    };
    NotificationTarget::of(&subjects).map_or_else(
        || {
            refuse_as(
                StatusCode::NOT_FOUND,
                Some(NO_TARGET_ERROR_KEY),
                "the notification names nothing to open",
            )
        },
        |target| Json(target).into_response(),
    )
}
