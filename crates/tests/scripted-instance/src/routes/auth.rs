//! Discovery, health, the sign-in exchanges and identity.
//!
//! A harness session is the user's own: a session token is minted from
//! the user's personal access token, and the device-link page approves
//! itself, so both the loopback-callback and the paste-code flow complete
//! without a browser. Beside the session token a sign-in returns the device
//! token the Drive sync feed trades for its own.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::header::{LOCATION, RETRY_AFTER};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde_json::{Map, Value, json};
use systemprompt_identifiers::{SessionId, headers as names};
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::gateway::{
    DevicePatResponse, EXCHANGE_CODE_EXPIRED, EXCHANGE_CODE_UNKNOWN, WhoamiResponse,
};
use systemprompt_models::bridge::instance::{BridgeDiscovery, DISCOVERY_CONTRACT};
use systemprompt_models::bridge::session::{Capabilities, Health};
use systemprompt_models::documents::BRIDGE_DEVICE_AUDIENCE;

use super::{bearer, person, refuse, refuse_as, session, unauthorized};
use crate::access::PairingRefusal;
use crate::state::{Admitted, InstanceState, Redemption};
use crate::token::{DEVICE_TOKEN_USE, SESSION_USE, TOKEN_TTL_SECS};

const DISPLAY_NAME: &str = "Scripted Instance";
const LOOPBACK_REDIRECTS: [&str; 2] = ["http://127.0.0.1:", "http://localhost:"];

pub(crate) async fn health() -> Json<Health> {
    Json(Health {
        status: Some("healthy".to_owned()),
        version: Some(env!("CARGO_PKG_VERSION").to_owned()),
    })
}

pub(crate) async fn discovery(State(state): State<Arc<InstanceState>>) -> Json<BridgeDiscovery> {
    let mut branding = state
        .appearance
        .as_ref()
        .map(|appearance| appearance.branding.clone())
        .unwrap_or_default();
    branding
        .display_name
        .get_or_insert_with(|| DISPLAY_NAME.to_owned());
    Json(BridgeDiscovery {
        contract: DISCOVERY_CONTRACT.to_owned(),
        device_link_path: ApiPaths::BRIDGE_DEVICE_LINK_FALLBACK.to_owned(),
        identity_path: ApiPaths::BRIDGE_WHOAMI.to_owned(),
        branding,
        enabled_hosts: Vec::new(),
        clients: state.clients.clone(),
        host_offers: BTreeMap::from([(state.harness.host().clone(), state.harness.offer())]),
    })
}

pub(crate) async fn capabilities() -> Json<Capabilities> {
    Json(Capabilities {
        modes: vec![
            Capabilities::MODE_PAT.to_owned(),
            Capabilities::MODE_SESSION.to_owned(),
            Capabilities::MODE_OAUTH_CLIENT.to_owned(),
        ],
    })
}

pub(crate) async fn device_link(
    State(state): State<Arc<InstanceState>>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    person::note_challenge(&state, &query);
    let Some(redirect) = query.get("redirect") else {
        return Json(json!({ "code": state.issue_code() })).into_response();
    };
    if !LOOPBACK_REDIRECTS
        .iter()
        .any(|origin| redirect.starts_with(origin))
    {
        return refuse(
            StatusCode::BAD_REQUEST,
            "the redirect must be a loopback address",
        );
    }
    let joiner = if redirect.contains('?') { '&' } else { '?' };
    let location = format!("{redirect}{joiner}code={}", state.issue_code());
    (StatusCode::SEE_OTHER, [(LOCATION, location)]).into_response()
}

pub(crate) async fn code_to_pat(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
) -> Response {
    if let Err(refused) = redeemed(&state, &admitted) {
        return refused;
    }
    Json(DevicePatResponse {
        pat: state.pat.as_str().to_owned(),
        ui_code: person::ui_code(&state),
    })
    .into_response()
}

pub(crate) async fn code_to_session(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Extension(admitted): Extension<Admitted>,
) -> Response {
    if let Err(refused) = redeemed(&state, &admitted) {
        return refused;
    }
    Json(mint_session(&state, &headers)).into_response()
}

pub(crate) async fn pat_to_session(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
) -> Response {
    if bearer(&headers) != Some(state.pat.as_str()) {
        return unauthorized("the personal access token is not this instance's");
    }
    if !state.mint_honoured() {
        return unauthorized("the instance refuses this credential");
    }
    Json(mint_session(&state, &headers)).into_response()
}

pub(crate) async fn whoami(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    Json(WhoamiResponse {
        user_id: Some(state.user.user_id.clone()),
        tenant_id: state.user.tenant_id.clone(),
        email: Some(state.user.email.clone()),
        display_name: Some(state.user.display_name.clone()),
        roles: state.user.roles.clone(),
        ..WhoamiResponse::default()
    })
    .into_response()
}

fn redeemed(state: &InstanceState, admitted: &Admitted) -> Result<(), Response> {
    let code = admitted
        .json()
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match state.redeem_code(code) {
        Redemption::Redeemed => Ok(()),
        Redemption::Spent | Redemption::Refused(PairingRefusal::Expired) => Err(refuse_as(
            StatusCode::UNAUTHORIZED,
            Some(EXCHANGE_CODE_EXPIRED),
            "the one-time code has expired or was already used",
        )),
        Redemption::Unknown => Err(refuse_as(
            StatusCode::UNAUTHORIZED,
            Some(EXCHANGE_CODE_UNKNOWN),
            "the one-time code is unknown",
        )),
        Redemption::Refused(PairingRefusal::RateLimited { retry_after_secs }) => {
            let mut refused = refuse(
                StatusCode::TOO_MANY_REQUESTS,
                "too many code exchanges; try again later",
            );
            if let Some(secs) = retry_after_secs {
                refused
                    .headers_mut()
                    .insert(RETRY_AFTER, HeaderValue::from(secs));
            }
            Err(refused)
        },
    }
}

fn mint_session(state: &InstanceState, headers: &HeaderMap) -> Value {
    let session_id = headers
        .get(names::SESSION_ID)
        .and_then(|value| value.to_str().ok())
        .and_then(|raw| SessionId::try_new(raw).ok())
        .unwrap_or_else(SessionId::generate);
    let mut claims = Map::new();
    claims.insert("sub".to_owned(), json!(state.user.user_id));
    claims.insert("session_id".to_owned(), json!(session_id));
    claims.insert("email".to_owned(), json!(state.user.email));
    claims.insert("roles".to_owned(), json!(state.user.roles));
    claims.insert("iss".to_owned(), json!(state.base_url));
    if let Some(tenant) = &state.user.tenant_id {
        claims.insert("tenant_id".to_owned(), json!(tenant));
    }
    let mut device = claims.clone();
    device.insert("aud".to_owned(), json!(BRIDGE_DEVICE_AUDIENCE));
    json!({
        "token": state.keys.mint(SESSION_USE, claims),
        "device_token": state.keys.mint(DEVICE_TOKEN_USE, device),
        "ttl": TOKEN_TTL_SECS,
        "headers": {
            names::SESSION_ID: session_id,
            names::USER_ID: state.user.user_id,
        },
    })
}
