//! `POST /v1/auth/bridge/session-pat`: redeems a device-link exchange code.
//!
//! The reply carries the device's durable key and, when the link was approved
//! for a `person_ui` client, an authorization code for that person's UI
//! session. The authorization code is bound to the PKCE challenge the client
//! sent to the approving page and to the device key minted here. The client
//! redeems it at the token endpoint with its verifier, so the device key alone
//! opens no UI session, and the session's refresh is refused once the key is
//! revoked. A device key whose UI code cannot be minted is revoked and the
//! request fails; no key is handed out without the session the link asked for.
//!
//! The device key expires at the `security.api_keys.max_lifetime_days`
//! ceiling, or after [`DEFAULT_DEVICE_KEY_DAYS`] when no ceiling is set, so a
//! linked device signs in again rather than holding a key that never lapses.
//!
//! A code that redeems nothing is refused with an `error_key`:
//! `exchange_code_expired` when the instance issued it (it has expired or
//! was already redeemed), `exchange_code_unknown` when it never did.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, TimeDelta, Utc};
use serde::Deserialize;
use systemprompt_extension::router::ApiHttpError;
use systemprompt_identifiers::{ApiKeyId, UserId};
use systemprompt_models::api::ApiError;
use systemprompt_models::bridge::gateway::{
    DevicePatResponse, EXCHANGE_CODE_EXPIRED, EXCHANGE_CODE_UNKNOWN,
};
use systemprompt_oauth::repository::{MintAuthCodeParams, OAuthRepository, StoredUiGrant};
use systemprompt_oauth::services::{hash_exchange_code, refuse_service_account};
use systemprompt_users::{ApiKeyKind, ApiKeyLimits, IssueApiKeyParams};

use super::{BridgeAuthState, oauth_error, users_error};

const DEFAULT_DEVICE_NAME: &str = "bridge device-link";
const S256: &str = "S256";
pub const DEFAULT_DEVICE_KEY_DAYS: u32 = 90;

#[derive(Debug, Deserialize)]
pub struct SessionPatBody {
    pub code: String,
    #[serde(default)]
    pub device_name: Option<String>,
}

pub async fn session_pat(
    State(state): State<BridgeAuthState>,
    Json(body): Json<SessionPatBody>,
) -> Result<Json<DevicePatResponse>, ApiHttpError> {
    let code = body.code.trim();
    if code.is_empty() {
        return Err(ApiHttpError::bad_request("missing exchange code"));
    }
    let device_name = body
        .device_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_DEVICE_NAME);

    let repo = &state.oauth;
    let code_hash = hash_exchange_code(code);
    let Some(link) = repo
        .consume_device_link_code(&code_hash)
        .await
        .map_err(oauth_error)?
    else {
        return Err(refused_code(repo, &code_hash).await);
    };
    let user = state
        .users
        .find_by_id(&link.user_id)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "user lookup for the session PAT failed");
            ApiHttpError::internal("user lookup failed", error)
        })?
        .ok_or_else(|| ApiHttpError::unauthorized("exchange code user no longer exists"))?;
    refuse_service_account(user.is_service_account, &link.user_id).map_err(oauth_error)?;

    let service = &state.api_keys;
    let issued = service
        .issue(IssueApiKeyParams {
            user_id: &link.user_id,
            name: device_name,
            expires_at: Some(device_key_expiry(state.config.api_key_max_lifetime_days)),
            limits: &ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: ApiKeyKind::Device,
        })
        .await
        .map_err(users_error)?;

    let ui_code = match &link.ui_grant {
        None => None,
        Some(grant) => match mint_ui_code(repo, &link.user_id, grant, &issued.record.id).await {
            Ok(code) => Some(code),
            Err(error) => {
                if let Err(undo) = service.revoke(&issued.record.id, &link.user_id).await {
                    tracing::error!(
                        api_key_id = %issued.record.id,
                        error = %undo,
                        "A device key whose UI code failed could not be revoked"
                    );
                }
                return Err(error);
            },
        },
    };

    Ok(Json(DevicePatResponse {
        pat: issued.secret,
        ui_code,
    }))
}

#[must_use]
pub fn device_key_expiry(max_lifetime_days: Option<u32>) -> DateTime<Utc> {
    let days = max_lifetime_days.unwrap_or(DEFAULT_DEVICE_KEY_DAYS);
    Utc::now() + TimeDelta::days(i64::from(days))
}

async fn refused_code(repo: &OAuthRepository, code_hash: &str) -> ApiHttpError {
    match repo.device_link_code_issued(code_hash).await {
        Ok(true) => ApiHttpError::from(
            ApiError::unauthorized("exchange code expired or already consumed")
                .with_error_key(EXCHANGE_CODE_EXPIRED),
        ),
        Ok(false) => ApiHttpError::from(
            ApiError::unauthorized("exchange code unknown").with_error_key(EXCHANGE_CODE_UNKNOWN),
        ),
        Err(error) => oauth_error(error),
    }
}

async fn mint_ui_code(
    repo: &OAuthRepository,
    user_id: &UserId,
    grant: &StoredUiGrant,
    device_key: &ApiKeyId,
) -> Result<String, ApiHttpError> {
    let code = repo
        .mint_device_authorization_code(
            MintAuthCodeParams {
                client_id: &grant.client_id,
                user_id,
                redirect_uri: &grant.redirect_uri,
                scope: Some(&grant.scope),
                code_challenge: &grant.code_challenge,
                code_challenge_method: S256,
                resource: None,
                authenticated_at: grant.authenticated_at,
            },
            device_key,
        )
        .await
        .map_err(oauth_error)?;
    Ok(code.as_str().to_owned())
}
