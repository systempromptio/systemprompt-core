//! `GET /mobile/discovery` and `POST /mobile/token`, the code exchange.
//!
//! The exchange takes the one-time code, its PKCE verifier and the phone's
//! peer id, and answers with a mobile credential (`sprm1_`, kept only as
//! its SHA-256) and a one-hour token. Every failure of the code itself
//! (unknown, used, expired, wrong verifier) is the same `invalid_grant`, so
//! the answer says nothing about which. A code presented twice revokes the
//! device its first use created.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use systemprompt_identifiers::UserId;
use systemprompt_relay::audit::RelayAuditEvent;
use systemprompt_relay::credential::{CredentialHash, MobileCredential};
use systemprompt_relay::ids::RelayDeviceId;
use systemprompt_relay::store::{CodeRedemption, DeviceRecord, RedeemOutcome};

use super::REDIRECT_URI;
use super::jwt::{self, MobileToken};
use super::params::{challenge_of, valid_verifier};
use crate::accounts::MobileAccount;
use crate::auth::RelayAuthError;
use crate::error::RelayHttpError;
use crate::paths::{
    DEVICE_SOCKET, MOBILE_AUTHORIZE, MOBILE_REFRESH, MOBILE_REVOKE, MOBILE_SESSION, MOBILE_TOKEN,
    full,
};
use crate::state::RelayHttpState;
use crate::wire::{
    MobileAccountView, MobileDiscovery, MobileSessionAnswer, MobileSignedIn, MobileTokenRequest,
};

pub(super) fn no_store(status: StatusCode, body: impl Serialize) -> Response {
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::PRAGMA, "no-cache"),
        ],
        Json(body),
    )
        .into_response()
}

pub(super) fn session(
    token: MobileToken,
    device: RelayDeviceId,
    account: &MobileAccount,
) -> MobileSessionAnswer {
    MobileSessionAnswer {
        token: token.token,
        token_type: "Bearer".to_owned(),
        expires_in: token.expires_in,
        device_id: device,
        account: MobileAccountView {
            id: account.user.clone(),
            email: account.email.clone(),
            name: account.name.clone(),
        },
    }
}

pub(super) fn mint(
    state: &RelayHttpState,
    account: &MobileAccount,
    device: RelayDeviceId,
) -> Result<MobileToken, RelayHttpError> {
    jwt::mint(state.authority.as_ref(), account, device).map_err(|error| {
        tracing::error!(%error, "relay mobile: token issue failed");
        RelayHttpError::Signing
    })
}

pub(super) fn cut(state: &RelayHttpState, user: UserId, device: RelayDeviceId) {
    state.hub.revoke(device);
    state
        .audit
        .record(&RelayAuditEvent::Revoke { user, device });
}

pub async fn discovery(State(state): State<RelayHttpState>) -> Json<MobileDiscovery> {
    Json(MobileDiscovery {
        version: 1,
        display_name: state.branding.display_name.clone(),
        redirect_uri: REDIRECT_URI.to_owned(),
        authorize_path: full(MOBILE_AUTHORIZE),
        token_path: full(MOBILE_TOKEN),
        refresh_path: full(MOBILE_REFRESH),
        session_path: full(MOBILE_SESSION),
        revoke_path: full(MOBILE_REVOKE),
        device_socket_path: full(DEVICE_SOCKET),
        code_challenge_methods: vec!["S256".to_owned()],
    })
}

fn signed_in(
    state: &RelayHttpState,
    outcome: RedeemOutcome,
) -> Result<(DeviceRecord, Option<RelayDeviceId>), RelayHttpError> {
    match outcome {
        RedeemOutcome::SignedIn { device, replaced } => Ok((device, replaced)),
        RedeemOutcome::Used { user, revoked } => {
            if let Some(device) = revoked {
                cut(state, user, device);
            }
            Err(RelayHttpError::InvalidGrant)
        },
        RedeemOutcome::Unknown | RedeemOutcome::Expired | RedeemOutcome::Mismatch => {
            Err(RelayHttpError::InvalidGrant)
        },
        RedeemOutcome::DeviceLimit => Err(RelayHttpError::DeviceLimit),
        RedeemOutcome::PeerTaken => Err(RelayHttpError::PeerTaken),
    }
}

pub async fn exchange(
    State(state): State<RelayHttpState>,
    request: Result<Json<MobileTokenRequest>, JsonRejection>,
) -> Result<Response, RelayHttpError> {
    let Json(request) = request.map_err(|_unreadable| {
        RelayHttpError::BadRequest("the body is {code, code_verifier, peer_id}")
    })?;
    if !valid_verifier(&request.code_verifier) {
        return Err(RelayHttpError::BadRequest(
            "code_verifier is 43 to 128 unreserved characters",
        ));
    }
    let code = CredentialHash::of_code(&request.code).ok_or(RelayHttpError::InvalidGrant)?;
    let (credential, hash) = MobileCredential::mint();
    let redemption = CodeRedemption {
        code,
        challenge: challenge_of(&request.code_verifier),
        device: RelayDeviceId::generate(),
        peer: request.peer_id,
        credential: hash,
        now: state.clock.now(),
        max_devices: state.limits.devices_per_user,
    };
    let (device, replaced) = signed_in(&state, state.store.redeem_code(&redemption).await?)?;
    if let Some(previous) = replaced {
        cut(&state, device.user.clone(), previous);
    }
    let Some(account) = state.accounts.find_person(&device.user).await? else {
        state
            .store
            .revoke_device(&device.user, device.id, redemption.now)
            .await?;
        cut(&state, device.user.clone(), device.id);
        return Err(RelayAuthError::UnknownUser.into());
    };
    state.audit.record(&RelayAuditEvent::MobileSignIn {
        user: device.user.clone(),
        device: device.id,
    });
    let token = mint(&state, &account, device.id)?;
    Ok(no_store(
        StatusCode::OK,
        MobileSignedIn {
            credential: credential.expose().to_owned(),
            peer_id: device.peer,
            session: session(token, device.id, &account),
        },
    ))
}
