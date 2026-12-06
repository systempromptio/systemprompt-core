//! The route handlers, and what they share: reading a credential and
//! refusing a request.

pub(crate) mod approvals;
pub(crate) mod attach;
pub(crate) mod auth;
pub(crate) mod brain;
pub(crate) mod consumer;
pub(crate) mod decisions;
pub(crate) mod documents;
pub(crate) mod drive;
pub(crate) mod hooks;
pub(crate) mod manage;
pub(crate) mod model;
pub(crate) mod notify;
pub(crate) mod person;
pub(crate) mod release;
pub(crate) mod schedules;
pub(crate) mod session_manage;
pub(crate) mod sessions;
pub(crate) mod sync;

use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use std::sync::atomic::Ordering;

use serde_json::{Map, Value};
use systemprompt_identifiers::headers as names;
use systemprompt_models::bridge::envelope::ErrorEnvelope;

use crate::state::{Admitted, InstanceState};
use crate::token::{HOOK_USE, SESSION_USE};

const BEARER: &str = "Bearer ";
const UNSCRIPTED: &str = "unscripted";

pub(crate) fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(names::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_at_checked(BEARER.len())?;
    scheme.eq_ignore_ascii_case(BEARER).then_some(token.trim())
}

pub(crate) fn refuse(status: StatusCode, message: &str) -> Response {
    refuse_as(status, None, message)
}

pub(crate) fn refuse_as(status: StatusCode, error_key: Option<&str>, message: &str) -> Response {
    let envelope = ErrorEnvelope {
        code: Some(status.as_u16().to_string()),
        message: Some(message.to_owned()),
        error_key: error_key.map(str::to_owned),
        at_limit: None,
        timestamp: None,
    };
    (status, Json(envelope)).into_response()
}

/// Answers a request for a `kind` (a session, an approval, a document, a
/// schedule) that no fixture holds: 404, and the request is flagged as
/// unscripted in the log, so a test sees the gap rather than a silent miss.
pub(crate) fn unscripted(
    state: &InstanceState,
    admitted: &Admitted,
    kind: &str,
    id: &str,
) -> Response {
    let reason = format!("no {kind} {id:?} is scripted");
    state.flag_unscripted(admitted.sequence, reason.clone());
    refuse_as(StatusCode::NOT_FOUND, Some(UNSCRIPTED), &reason)
}

pub(crate) fn unauthorized(what: &str) -> Response {
    refuse(StatusCode::UNAUTHORIZED, what)
}

pub(crate) fn session(
    state: &InstanceState,
    headers: &HeaderMap,
) -> Result<Map<String, Value>, Response> {
    if state.refusing.load(Ordering::SeqCst) {
        return Err(unauthorized("the instance refuses this credential"));
    }
    bearer(headers)
        .and_then(|token| state.keys.claims(SESSION_USE, token))
        .ok_or_else(|| unauthorized("a session token this instance issued is required"))
}

pub(crate) fn hook(state: &InstanceState, headers: &HeaderMap) -> Result<(), Response> {
    bearer(headers)
        .and_then(|token| state.keys.claims(HOOK_USE, token))
        .map(|_claims| ())
        .ok_or_else(|| unauthorized("a hook token this instance issued is required"))
}

pub(crate) fn holds_model_credential(state: &InstanceState, headers: &HeaderMap) -> bool {
    if state.refusing.load(Ordering::SeqCst) {
        return false;
    }
    let api_key = headers
        .get(names::API_KEY)
        .and_then(|value| value.to_str().ok());
    bearer(headers).or(api_key).is_some_and(|credential| {
        credential == state.pat.as_str() || state.keys.claims(SESSION_USE, credential).is_some()
    })
}
