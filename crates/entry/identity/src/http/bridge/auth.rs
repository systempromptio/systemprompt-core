//! Bridge authentication handlers for the gateway router.
//!
//! The JWT/session paths funnel through `systemprompt_oauth`'s
//! `issue_bridge_access`. The durable PAT path consumes the same exchange code,
//! then mints a first-class API key via the users `ApiKeyService` (see
//! `device_link`) — the two domains are composed in this member, rather than
//! wiring an `oauth → users` edge into either domain crate. Both handlers that
//! take a credential read it with `extract_credential`, the reading the
//! gateway's role gate judges, so the gate and the handler never disagree on
//! which credential a request presents. Every key's token is bound to the
//! key's own gateway session (`api_key_sessions`), never the caller's
//! `x-session-id`, so revoking the key revokes that session and the token
//! stops authenticating at once. A purpose-bound key keeps its session even
//! once it has ended, so it ends when the key's issuer ends that session; a
//! person's key whose session has ended is bound to a fresh one. Every bind
//! holds the key row and refuses a revoked or expired key, and the exchange
//! confirms the bind once the session row exists, so a revocation racing the
//! exchange ends that session instead of leaving it live. A
//! purpose-bound token provisions no OAuth client: the client's secret would
//! mint tokens with no purpose that no revocation of the purpose reaches.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, header};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use systemprompt_extension::router::ApiHttpError;
use systemprompt_identifiers::{JwtToken, SessionId};
use systemprompt_oauth::services::{
    BridgeAccessRequest, BridgeAuthResult, BridgeExchangeRequest, BridgeOAuthClient,
    exchange_bridge_session_code, issue_bridge_access, provision_bridge_oauth_client,
};
use systemprompt_oauth_issuance::surface::IdentityConfigView;
use systemprompt_security::extraction::extract_credential;
use systemprompt_security::http::{ClientIp, resolve_client_ip, resolve_request_base_url};
use systemprompt_users::UserError;

use super::{BridgeAuthState, credential_error, oauth_error, users_error};

#[derive(Debug, Serialize)]
pub struct AuthResponse {
    pub token: String,
    pub ttl: u64,
    pub headers: HashMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_token: Option<String>,
    // Why: when the person's sign-in on the device ends (the presented key's
    // expiry), so the device warns before it must sign in again; a key without
    // an expiry sends none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person_until: Option<DateTime<Utc>>,
}

impl From<BridgeAuthResult> for AuthResponse {
    fn from(r: BridgeAuthResult) -> Self {
        Self {
            token: r.token,
            ttl: r.ttl,
            headers: r.headers,
            device_token: r.device_token,
            person_until: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Capabilities {
    pub modes: Vec<&'static str>,
}

pub async fn capabilities() -> Json<Capabilities> {
    Json(Capabilities {
        modes: vec!["pat", "session", "oauth-client"],
    })
}

#[derive(Debug, Deserialize)]
pub struct SessionExchangeBody {
    pub code: String,
}

pub async fn pat(
    State(state): State<BridgeAuthState>,
    request: Request,
) -> Result<Json<AuthResponse>, ApiHttpError> {
    let pat_token = extract_credential(request.headers())
        .ok_or_else(|| ApiHttpError::unauthorized("Missing credential: a PAT"))?;

    let record = state
        .api_keys
        .verify(&pat_token)
        .await
        .map_err(users_error)?
        .ok_or_else(|| ApiHttpError::unauthorized("Invalid PAT"))?;

    let own_session = key_session(&state, &record).await?;
    let caller_ip = resolve_client_ip(
        request.headers(),
        request
            .extensions()
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>(),
        &state.config.trusted_proxies,
    );
    let result = issue_bridge_access(
        &state.keys,
        state.analytics.as_ref(),
        state.sessions.as_ref(),
        state.users.as_ref(),
        bridge_access_from_pat(
            BridgeAccessRequest::bridge(
                &state.config.jwt_issuer,
                request.headers(),
                caller_ip,
                &record.user_id,
            ),
            &record,
        )
        .with_session(Some(own_session.clone())),
    )
    .await
    .map_err(oauth_error)?;
    state
        .api_keys
        .confirm_session(&record.id, &own_session)
        .await
        .map_err(pat_bind_error)?;

    Ok(Json(AuthResponse {
        person_until: record.expires_at,
        ..result.into()
    }))
}

async fn key_session(
    state: &BridgeAuthState,
    record: &systemprompt_users::UserApiKey,
) -> Result<SessionId, ApiHttpError> {
    let bound = state
        .api_keys
        .own_session(&record.id)
        .await
        .map_err(pat_bind_error)?;
    if record.purpose.is_some() {
        return Ok(bound);
    }
    let live = state
        .sessions
        .find_active_session_by_id(&bound)
        .await
        .map_err(|error| ApiHttpError::internal("session lookup failed", error))?;
    if live.is_some_and(|session| {
        session
            .user_id
            .is_some_and(|owner| owner.as_str() == record.user_id.as_str())
    }) {
        return Ok(bound);
    }
    state
        .api_keys
        .rebind_session(&record.id)
        .await
        .map_err(pat_bind_error)
}

fn pat_bind_error(error: UserError) -> ApiHttpError {
    match error {
        UserError::ApiKeyNotLive(_) => ApiHttpError::unauthorized("Invalid PAT"),
        other => users_error(other),
    }
}

fn bridge_access_from_pat<'a>(
    request: BridgeAccessRequest<'a>,
    record: &systemprompt_users::UserApiKey,
) -> BridgeAccessRequest<'a> {
    let request = request.with_purpose(record.purpose.clone());
    if record.is_interactive_host() {
        request.interactive()
    } else {
        request
    }
}

pub async fn session(
    State(state): State<BridgeAuthState>,
    ClientIp(caller_ip): ClientIp,
    headers: HeaderMap,
    Json(body): Json<SessionExchangeBody>,
) -> Result<Json<AuthResponse>, ApiHttpError> {
    if body.code.trim().is_empty() {
        return Err(ApiHttpError::bad_request("missing exchange code"));
    }

    let result = exchange_bridge_session_code(
        &state.oauth,
        state.analytics.as_ref(),
        state.sessions.as_ref(),
        state.users.as_ref(),
        BridgeExchangeRequest {
            request_headers: &headers,
            caller_ip,
            code: body.code.trim(),
            keys: &state.keys,
            issuer: &state.config.jwt_issuer,
        },
    )
    .await
    .map_err(oauth_error)?
    .ok_or_else(|| {
        ApiHttpError::unauthorized("exchange code invalid, expired, or already consumed")
    })?;

    Ok(Json(result.into()))
}

pub async fn provision_oauth_client(
    State(state): State<BridgeAuthState>,
    request: Request,
) -> Result<Json<BridgeOAuthClient>, ApiHttpError> {
    let bearer = extract_credential(request.headers())
        .ok_or_else(|| ApiHttpError::unauthorized("Missing credential: a bridge JWT"))?;

    let (claims, _user) = state
        .authenticator
        .decode_for_gateway(&JwtToken::new(bearer))
        .await
        .map_err(credential_error)?;
    if claims.purpose.is_some() {
        return Err(ApiHttpError::forbidden(
            "a purpose-bound credential cannot provision an OAuth client",
        ));
    }

    let token_endpoint = build_token_endpoint(&state.config, request.headers())?;

    let result = provision_bridge_oauth_client(&state.oauth, &claims.user_id, token_endpoint)
        .await
        .map_err(oauth_error)?;

    Ok(Json(result))
}

fn build_token_endpoint(
    cfg: &IdentityConfigView,
    headers: &HeaderMap,
) -> Result<String, ApiHttpError> {
    let configured = url::Url::parse(&cfg.api_external_url)
        .map_err(|e| ApiHttpError::internal("Configured external URL is invalid", e))?;
    let raw_host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    let base = resolve_request_base_url(raw_host, &configured);
    Ok(format!("{}/api/v1/core/oauth/token", base.as_str()))
}
