//! `POST /pairings` (desktop) and `POST /pairings/claim` (phone).
//!
//! The pairing token travels in the JSON body, never in the URI, so no access
//! log or proxy records it. The desktop shows it (as a code or a QR), the
//! phone claims it, and both ends are confirmed: the desktop through its own
//! person token, the phone by the token it redeems once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, StatusCode};
use systemprompt_relay::audit::RelayAuditEvent;
use systemprompt_relay::credential::{CredentialHash, DeviceCredential, PairingToken};
use systemprompt_relay::ids::{PairingId, RelayDeviceId};
use systemprompt_relay::store::{ClaimOutcome, NewPairing, PairingOutcome, PhoneClaim};

use crate::accounts::require_person;
use crate::auth::{bearer, verify_desktop};
use crate::error::RelayHttpError;
use crate::state::RelayHttpState;
use crate::wire::{ClaimRequest, Claimed, PairingCreated};

const MAX_NAME_CHARS: usize = 64;
const DEFAULT_NAME: &str = "Phone";

pub async fn create(
    State(state): State<RelayHttpState>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<PairingCreated>), RelayHttpError> {
    let desktop = verify_desktop(state.authority.as_ref(), bearer(&headers)?)?;
    require_person(state.accounts.as_ref(), &desktop.user).await?;
    let now = state.clock.now();
    let ttl = chrono::Duration::from_std(state.limits.pairing_ttl)
        .map_err(|_out_of_range| RelayHttpError::BadRequest("pairing ttl out of range"))?;
    let (token, hash) = PairingToken::mint();
    let pairing = NewPairing {
        id: PairingId::generate(),
        user: desktop.user,
        token: hash,
        created_at: now,
        expires_at: now + ttl,
    };
    match state
        .store
        .insert_pairing(&pairing, state.limits.open_pairings_per_user)
        .await?
    {
        PairingOutcome::Inserted => {},
        PairingOutcome::TooMany => return Err(RelayHttpError::TooManyPairings),
    }
    state.audit.record(&RelayAuditEvent::PairingCreated {
        user: pairing.user.clone(),
        pairing: pairing.id,
    });
    Ok((
        StatusCode::CREATED,
        Json(PairingCreated {
            pairing_id: pairing.id,
            token: token.expose().to_owned(),
            expires_at: pairing.expires_at,
        }),
    ))
}

pub fn device_name(raw: &str) -> Result<String, RelayHttpError> {
    let name = raw.trim();
    if name.chars().any(char::is_control) || name.chars().count() > MAX_NAME_CHARS {
        return Err(RelayHttpError::BadRequest(
            "a device name is at most 64 printable characters",
        ));
    }
    Ok(if name.is_empty() {
        DEFAULT_NAME.to_owned()
    } else {
        name.to_owned()
    })
}

fn claimed(
    outcome: ClaimOutcome,
) -> Result<(systemprompt_relay::store::DeviceRecord, PairingId), RelayHttpError> {
    match outcome {
        ClaimOutcome::Claimed { device, pairing } => Ok((device, pairing)),
        ClaimOutcome::Unknown => Err(RelayHttpError::PairingUnknown),
        ClaimOutcome::Used => Err(RelayHttpError::PairingUsed),
        ClaimOutcome::Expired => Err(RelayHttpError::PairingExpired),
        ClaimOutcome::DeviceLimit => Err(RelayHttpError::DeviceLimit),
        ClaimOutcome::PeerTaken => Err(RelayHttpError::PeerTaken),
    }
}

pub async fn claim(
    State(state): State<RelayHttpState>,
    request: Result<Json<ClaimRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<Claimed>), RelayHttpError> {
    let Json(request) = request
        .map_err(|_unreadable| RelayHttpError::BadRequest("the body is {token, peer_id, name}"))?;
    let token =
        CredentialHash::of_pairing_token(&request.token).ok_or(RelayHttpError::PairingUnknown)?;
    let name = device_name(&request.name)?;
    let (credential, hash) = DeviceCredential::mint();
    let claim = PhoneClaim {
        token,
        device: RelayDeviceId::generate(),
        peer: request.peer_id,
        name,
        credential: hash,
        now: state.clock.now(),
        max_devices: state.limits.devices_per_user,
    };
    let (device, pairing) = claimed(state.store.claim_pairing(&claim).await?)?;
    if state.accounts.find_person(&device.user).await?.is_none() {
        state
            .store
            .revoke_device(&device.user, device.id, claim.now)
            .await?;
        return Err(RelayHttpError::PairingUnknown);
    }
    state.audit.record(&RelayAuditEvent::Pair {
        user: device.user.clone(),
        pairing,
        device: device.id,
    });
    Ok((
        StatusCode::CREATED,
        Json(Claimed {
            device_id: device.id,
            peer_id: device.peer,
            credential: credential.expose().to_owned(),
        }),
    ))
}
