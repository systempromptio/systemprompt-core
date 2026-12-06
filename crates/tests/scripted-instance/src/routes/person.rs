//! The person's UI session of a device link, as far as a phone's sign-in
//! reaches it: the device-link page notes the `person_ui` PKCE challenge, the
//! code exchange then answers a `ui_code`, the token endpoint redeems it with
//! a verifier and rotates the refresh token only beside this instance's PAT,
//! and `/revoke` with the live UI-session bearer ends the grant.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use serde_json::json;
use systemprompt_models::bridge::gateway::{DEVICE_LINK_UI_CODE_CHALLENGE, UI_REFRESH_DEVICE_PAT};

use super::bearer;
use crate::state::{InstanceState, lock};

pub(crate) const UI_CODE: &str = "scripted-ui-code";

pub(crate) fn note_challenge(state: &InstanceState, query: &BTreeMap<String, String>) {
    if let Some(challenge) = query.get(DEVICE_LINK_UI_CODE_CHALLENGE) {
        lock(&state.person).challenge = Some(challenge.clone());
    }
}

pub(crate) fn ui_code(state: &InstanceState) -> Option<String> {
    lock(&state.person)
        .challenge
        .is_some()
        .then(|| UI_CODE.to_owned())
}

pub(crate) fn token(state: &InstanceState, form: &BTreeMap<String, String>) -> Option<Response> {
    let field = |name: &str| form.get(name).map(String::as_str);
    let mut grant = lock(&state.person);
    let admitted = match field("grant_type")? {
        "authorization_code" => {
            grant.challenge.is_some()
                && field("code") == Some(UI_CODE)
                && field("code_verifier").is_some_and(|verifier| verifier.len() >= 43)
        },
        "refresh_token" => {
            grant.refresh.is_some()
                && field("refresh_token") == grant.refresh.as_deref()
                && field(UI_REFRESH_DEVICE_PAT) == Some(state.pat.as_str())
        },
        _ => return None,
    };
    if !admitted {
        return Some(
            (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "invalid_grant" })),
            )
                .into_response(),
        );
    }
    grant.challenge = None;
    grant.issued = grant.issued.saturating_add(1);
    let access = format!("scripted-ui-access-{}", grant.issued);
    let refresh = format!("scripted-ui-refresh-{}", grant.issued);
    grant.access = Some(access.clone());
    grant.refresh = Some(refresh.clone());
    drop(grant);
    Some(
        Json(json!({
            "access_token": access,
            "token_type": "Bearer",
            "expires_in": 300,
            "refresh_token": refresh,
        }))
        .into_response(),
    )
}

pub(crate) async fn revoke(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Form(form): Form<BTreeMap<String, String>>,
) -> Response {
    let mut grant = lock(&state.person);
    if grant.access.is_none() || bearer(&headers) != grant.access.as_deref() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "invalid_token" })),
        )
            .into_response();
    }
    if form.get("token").map(String::as_str) == grant.refresh.as_deref() {
        grant.access = None;
        grant.refresh = None;
    }
    drop(grant);
    StatusCode::OK.into_response()
}
