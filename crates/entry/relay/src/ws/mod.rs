//! `GET /desktop` and `GET /device`: authenticate, then upgrade.
//!
//! Authentication happens before the upgrade, so a refused socket is a plain
//! HTTP 401 and never holds a tunnel. Each tunnel takes a permit from the
//! per-instance tunnel limit and runs on the background tasks, so a graceful
//! shutdown closes it with a reconnect hint and waits for it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod session;

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::WebSocketUpgrade;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::{DateTime, Utc};
use systemprompt_relay::hub::RelayEndpoint;
use systemprompt_relay::ids::{PeerId, PeerKind};
use systemprompt_relay::store::{DesktopRegistration, RegisterOutcome};
use tokio::sync::OwnedSemaphorePermit;

use crate::accounts::require_person;
use crate::auth::{RelayAuthError, bearer, verify_desktop, verify_device};
use crate::error::RelayHttpError;
use crate::paths::PEER_HEADER;
use crate::state::RelayHttpState;

fn permit(state: &RelayHttpState) -> Result<OwnedSemaphorePermit, RelayHttpError> {
    Arc::clone(&state.tunnels)
        .try_acquire_owned()
        .map_err(|_full| RelayHttpError::Overloaded)
}

fn lifetime(
    state: &RelayHttpState,
    expires_at: Option<DateTime<Utc>>,
) -> Result<Duration, RelayHttpError> {
    let cap = state.limits.session_lifetime;
    let Some(at) = expires_at else {
        return Ok(cap);
    };
    match (at - state.clock.now()).to_std() {
        Ok(left) if !left.is_zero() => Ok(left.min(cap)),
        _ => Err(RelayAuthError::Expired.into()),
    }
}

fn peer_header(headers: &HeaderMap) -> Result<PeerId, RelayHttpError> {
    let text = headers
        .get(PEER_HEADER)
        .and_then(|value| value.to_str().ok())
        .ok_or(RelayHttpError::BadRequest(
            "the x-relay-peer header is required",
        ))?;
    PeerId::parse_hex(text).ok_or(RelayHttpError::BadRequest("x-relay-peer is 32 hex digits"))
}

pub async fn desktop_socket(
    State(state): State<RelayHttpState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response, RelayHttpError> {
    let desktop = verify_desktop(state.authority.as_ref(), bearer(&headers)?)?;
    let peer = peer_header(&headers)?;
    let lifetime = lifetime(&state, Some(desktop.expires_at))?;
    require_person(state.accounts.as_ref(), &desktop.user).await?;
    let permit = permit(&state)?;
    let registration = DesktopRegistration {
        user: desktop.user.clone(),
        peer,
        now: state.clock.now(),
        max_devices: state.limits.devices_per_user,
    };
    let device = match state.store.register_desktop(&registration).await? {
        RegisterOutcome::Registered(device) => device,
        RegisterOutcome::DeviceLimit => return Err(RelayHttpError::DeviceLimit),
        RegisterOutcome::PeerTaken => return Err(RelayHttpError::PeerTaken),
    };
    let endpoint = RelayEndpoint {
        user: desktop.user,
        peer,
        device: device.id,
        kind: PeerKind::Desktop,
    };
    Ok(upgrade(ws, state, endpoint, lifetime, permit))
}

pub async fn device_socket(
    State(state): State<RelayHttpState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response, RelayHttpError> {
    let device = verify_device(&state.device_verifiers, bearer(&headers)?).await?;
    let lifetime = lifetime(&state, device.expires_at)?;
    let permit = permit(&state)?;
    state
        .store
        .touch_device(device.device, state.clock.now())
        .await?;
    let endpoint = RelayEndpoint {
        user: device.user,
        peer: device.peer,
        device: device.device,
        kind: PeerKind::Phone,
    };
    Ok(upgrade(ws, state, endpoint, lifetime, permit))
}

fn upgrade(
    ws: WebSocketUpgrade,
    state: RelayHttpState,
    endpoint: RelayEndpoint,
    lifetime: Duration,
    permit: OwnedSemaphorePermit,
) -> Response {
    let transport_limit = state.limits.max_envelope.saturating_mul(2);
    ws.max_message_size(transport_limit)
        .max_frame_size(transport_limit)
        .on_upgrade(move |socket| async move {
            let tasks = state.tasks.clone();
            let tunnel = session::Tunnel {
                state,
                endpoint,
                lifetime,
                permit,
            };
            tasks.spawn_cancellable("relay_tunnel", move |shutdown| {
                session::run(socket, tunnel, shutdown)
            });
        })
}
