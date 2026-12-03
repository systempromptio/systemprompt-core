//! `POST /mobile/refresh`, `GET /mobile/session` and `POST /mobile/revoke`.
//!
//! The credential refreshes the token and signs the phone out; a token proves
//! its account and device only while that device is live, so revoking the
//! device from the devices list (unpairing) ends all three.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use systemprompt_relay::credential::CredentialHash;
use systemprompt_relay::store::DeviceRecord;

use super::jwt;
use super::token::{cut, mint, no_store, session};
use crate::auth::{RelayAuthError, bearer};
use crate::error::RelayHttpError;
use crate::state::RelayHttpState;
use crate::wire::MobileSessionView;

async fn signed_in_device(
    state: &RelayHttpState,
    headers: &HeaderMap,
) -> Result<DeviceRecord, RelayHttpError> {
    let hash = CredentialHash::of_mobile_credential(bearer(headers)?)
        .ok_or(RelayAuthError::UnknownDevice)?;
    Ok(state
        .store
        .find_phone_by_credential(&hash)
        .await?
        .ok_or(RelayAuthError::UnknownDevice)?)
}

pub async fn refresh(
    State(state): State<RelayHttpState>,
    headers: HeaderMap,
) -> Result<Response, RelayHttpError> {
    let device = signed_in_device(&state, &headers).await?;
    let account = state
        .store
        .find_account(&device.user)
        .await?
        .ok_or(RelayAuthError::UnknownUser)?;
    let token = mint(&state, &account, device.id)?;
    Ok(no_store(
        StatusCode::OK,
        session(token, device.id, &account),
    ))
}

pub async fn current(
    State(state): State<RelayHttpState>,
    headers: HeaderMap,
) -> Result<Response, RelayHttpError> {
    let identity = jwt::verify(state.authority.as_ref(), bearer(&headers)?)?;
    let live = state
        .store
        .list_devices(&identity.user)
        .await?
        .into_iter()
        .any(|device| device.id == identity.device);
    if !live {
        return Err(RelayAuthError::UnknownDevice.into());
    }
    Ok(no_store(
        StatusCode::OK,
        MobileSessionView {
            user_id: identity.user,
            email: identity.email,
            name: identity.name,
            device_id: identity.device,
            expires_at: identity.expires_at,
        },
    ))
}

pub async fn revoke(
    State(state): State<RelayHttpState>,
    headers: HeaderMap,
) -> Result<StatusCode, RelayHttpError> {
    let device = signed_in_device(&state, &headers).await?;
    state
        .store
        .revoke_device(&device.user, device.id, state.clock.now())
        .await?;
    cut(&state, device.user, device.id);
    Ok(StatusCode::NO_CONTENT)
}
