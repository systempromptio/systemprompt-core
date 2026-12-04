//! Bridge session exchange code generation and consumption.
//!
//! A bridge exchange's `purpose` is the caller purpose bound to the credential
//! that authenticated it (an API key's `purpose`), stamped into the bridge JWT.
//! A request that names its `session` (a purpose-bound key's own gateway
//! session) is bound to that session whatever `x-session-id` the caller sends,
//! so the token ends with the session its key's issuer ends; the row is
//! created only when it does not exist yet, so an ended session stays ended.
//! Any other request adopts the caller's session when the caller owns it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod exchange;
mod provisioning;

pub use exchange::{
    BridgeExchangeCode, BridgeExchangeRequest, DeviceLinkUiRequest, exchange_bridge_session_code,
    hash_exchange_code, issue_bridge_exchange_code, issue_device_link_code,
};
pub use provisioning::{BridgeOAuthClient, provision_bridge_oauth_client};

use crate::error::OauthResult as Result;
use chrono::{Duration as ChronoDuration, Utc};
use http::HeaderMap;
use serde::Serialize;
use std::collections::HashMap;
use std::net::IpAddr;
use systemprompt_identifiers::{
    AccessTokenId, ClientId, PolicyVersion, SessionId, SessionSource, TraceId, UserId, headers,
};
use systemprompt_models::auth::{AuthenticatedUser, JwtAudience, Permission, TokenInteraction};
use systemprompt_models::documents::BRIDGE_DEVICE_AUDIENCE;
use systemprompt_models::sessions::is_role_purpose;
use systemprompt_security::keys::SigningKeys;
use systemprompt_traits::{
    AnalyticsProvider, CreateSessionInput, ExtractSignals, SessionProvider, UserProvider,
};

use crate::services::authenticated_user::load_authenticated_user;
use crate::services::generation::{JwtConfig, JwtSigningParams, generate_jwt};

const DEFAULT_ACCESS_TTL_SECONDS: u64 = 3600;

#[derive(Debug, Clone, Serialize)]
pub struct BridgeAuthResult {
    pub token: String,
    pub ttl: u64,
    pub headers: HashMap<String, String>,
    pub device_token: Option<String>,
}

#[derive(Debug)]
pub struct BridgeAccessRequest<'a> {
    pub issuer: &'a str,
    pub request_headers: &'a HeaderMap,
    pub caller_ip: Option<IpAddr>,
    pub user_id: &'a UserId,
    pub client_id: ClientId,
    pub session_source: SessionSource,
    pub ttl_seconds: u64,
    pub purpose: Option<String>,
    pub interactive: bool,
    pub session: Option<SessionId>,
}

impl<'a> BridgeAccessRequest<'a> {
    pub fn bridge(
        issuer: &'a str,
        request_headers: &'a HeaderMap,
        caller_ip: Option<IpAddr>,
        user_id: &'a UserId,
    ) -> Self {
        Self {
            issuer,
            request_headers,
            caller_ip,
            user_id,
            client_id: ClientId::bridge(),
            session_source: SessionSource::Bridge,
            ttl_seconds: DEFAULT_ACCESS_TTL_SECONDS,
            purpose: None,
            interactive: false,
            session: None,
        }
    }

    #[must_use]
    pub const fn interactive(mut self) -> Self {
        self.interactive = true;
        self
    }

    pub fn with_purpose(mut self, purpose: Option<String>) -> Self {
        self.purpose = purpose;
        self
    }

    pub fn with_session(mut self, session: Option<SessionId>) -> Self {
        self.session = session;
        self
    }
}

async fn adopt_or_mint_session(
    sessions: &dyn SessionProvider,
    request_headers: &HeaderMap,
    user_id: &UserId,
) -> SessionId {
    let requested_session = request_headers
        .get(headers::SESSION_ID)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(SessionId::new);
    match requested_session {
        Some(requested) => match sessions.find_session_by_id(&requested).await {
            Ok(Some(existing)) if existing.user_id.as_ref() == Some(user_id) => requested,
            Ok(None) => requested,
            Ok(Some(_)) => {
                tracing::warn!(
                    session_id = %requested,
                    user_id = %user_id,
                    "requested session belongs to a different user; minting a fresh session",
                );
                SessionId::generate()
            },
            Err(e) => {
                tracing::warn!(error = %e, "session ownership lookup failed; minting a fresh session");
                SessionId::generate()
            },
        },
        None => SessionId::generate(),
    }
}

pub async fn issue_bridge_access(
    keys: &SigningKeys,
    analytics: &dyn AnalyticsProvider,
    sessions: &dyn SessionProvider,
    users: &dyn UserProvider,
    request: BridgeAccessRequest<'_>,
) -> Result<BridgeAuthResult> {
    let BridgeAccessRequest {
        issuer,
        request_headers,
        caller_ip,
        user_id,
        client_id,
        session_source,
        ttl_seconds,
        purpose,
        interactive,
        session,
    } = request;

    let auth_user = load_authenticated_user(users, user_id).await?;

    let pinned = session.is_some();
    let session_id = match session {
        Some(own) => own,
        None => adopt_or_mint_session(sessions, request_headers, user_id).await,
    };
    let trace_id = TraceId::generate();
    let policy_version = PolicyVersion::unversioned();

    let ttl = ChronoDuration::seconds(i64::try_from(ttl_seconds).unwrap_or(i64::MAX));
    let interaction = (interactive && purpose.is_none()).then_some(TokenInteraction::Interactive);
    let device_config = (client_id == ClientId::bridge() && purpose.is_none())
        .then(|| device_jwt_config(&auth_user, ttl, interaction));
    let config = build_bridge_jwt_config(&auth_user, ttl, purpose, interaction);
    let signing = JwtSigningParams { issuer, keys };
    let mint = |config: JwtConfig| {
        generate_jwt(
            &auth_user,
            config,
            AccessTokenId::generate(),
            &session_id,
            &signing,
        )
    };
    let token = mint(config)?;
    let device_token = device_config.map(mint).transpose()?;

    let session_analytics = analytics.extract_analytics(
        request_headers,
        ExtractSignals {
            caller_ip,
            ..Default::default()
        },
    );
    let expires_at = Utc::now() + ChronoDuration::seconds(i64::try_from(ttl_seconds).unwrap_or(0));
    if !pinned || sessions.find_session_by_id(&session_id).await?.is_none() {
        sessions
            .create_session(CreateSessionInput {
                session_id: &session_id,
                user_id: Some(user_id),
                analytics: &session_analytics,
                session_source,
                is_bot: false,
                is_ai_crawler: false,
                expires_at,
            })
            .await?;
    }

    let hdrs = build_bridge_headers(&BridgeHeaderParams {
        user_id,
        session_id: &session_id,
        trace_id: &trace_id,
        client_id: &client_id,
        policy_version: &policy_version,
        session_source,
    });

    Ok(BridgeAuthResult {
        token,
        ttl: ttl_seconds,
        headers: hdrs,
        device_token,
    })
}

#[must_use]
pub fn bridge_permissions(owner: &[Permission], purpose: Option<&str>) -> Vec<Permission> {
    if purpose.is_some_and(is_role_purpose) {
        vec![Permission::User]
    } else {
        owner.to_vec()
    }
}

fn device_jwt_config(
    auth_user: &AuthenticatedUser,
    ttl: ChronoDuration,
    interaction: Option<TokenInteraction>,
) -> JwtConfig {
    JwtConfig {
        audience: vec![JwtAudience::Resource(BRIDGE_DEVICE_AUDIENCE.to_owned())],
        ..build_bridge_jwt_config(auth_user, ttl, None, interaction)
    }
}

fn build_bridge_jwt_config(
    auth_user: &AuthenticatedUser,
    ttl: ChronoDuration,
    purpose: Option<String>,
    interaction: Option<TokenInteraction>,
) -> JwtConfig {
    JwtConfig {
        permissions: bridge_permissions(auth_user.permissions(), purpose.as_deref()),
        audience: vec![JwtAudience::Bridge, JwtAudience::Mcp],
        expires_in: ttl,
        resource: None,
        plugin_id: None,
        client_id: Some(ClientId::bridge()),
        purpose,
        interaction,
        browser_session: false,
        ui_session: false,
        auth_time: None,
    }
}

struct BridgeHeaderParams<'a> {
    user_id: &'a UserId,
    session_id: &'a SessionId,
    trace_id: &'a TraceId,
    client_id: &'a ClientId,
    policy_version: &'a PolicyVersion,
    session_source: SessionSource,
}

fn build_bridge_headers(params: &BridgeHeaderParams<'_>) -> HashMap<String, String> {
    let mut hdrs = HashMap::new();
    hdrs.insert(headers::USER_ID.to_owned(), params.user_id.to_string());
    hdrs.insert(
        headers::SESSION_ID.to_owned(),
        params.session_id.to_string(),
    );
    hdrs.insert(headers::TRACE_ID.to_owned(), params.trace_id.to_string());
    hdrs.insert(headers::CLIENT_ID.to_owned(), params.client_id.to_string());
    hdrs.insert(
        headers::POLICY_VERSION.to_owned(),
        params.policy_version.to_string(),
    );
    hdrs.insert(
        headers::CALL_SOURCE.to_owned(),
        params.session_source.as_str().to_owned(),
    );
    hdrs
}
