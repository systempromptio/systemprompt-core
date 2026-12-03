//! `GET /devices` and `DELETE /devices/{device_id}` (desktop).
//!
//! Revoking a phone ends its credential, its socket within the sweep, and
//! every token its sign-in minted: a phone's token names its device, and a
//! revoked device's token is refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use systemprompt_relay::audit::RelayAuditEvent;
use systemprompt_relay::ids::RelayDeviceId;
use systemprompt_relay::store::RevokeOutcome;

use crate::auth::{bearer, verify_desktop};
use crate::error::RelayHttpError;
use crate::state::RelayHttpState;
use crate::wire::DeviceView;

pub async fn list(
    State(state): State<RelayHttpState>,
    headers: HeaderMap,
) -> Result<Json<Vec<DeviceView>>, RelayHttpError> {
    let desktop = verify_desktop(state.authority.as_ref(), bearer(&headers)?)?;
    let devices = state.store.list_devices(&desktop.user).await?;
    Ok(Json(
        devices
            .into_iter()
            .map(|device| DeviceView {
                online: state.hub.is_online(device.id),
                id: device.id,
                kind: device.kind,
                peer_id: device.peer,
                name: device.name,
                created_at: device.created_at,
                last_seen_at: device.last_seen_at,
            })
            .collect(),
    ))
}

pub async fn revoke(
    State(state): State<RelayHttpState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, RelayHttpError> {
    let desktop = verify_desktop(state.authority.as_ref(), bearer(&headers)?)?;
    let device: RelayDeviceId = id.parse().map_err(|_not_a_uuid| RelayHttpError::NotFound)?;
    match state
        .store
        .revoke_device(&desktop.user, device, state.clock.now())
        .await?
    {
        RevokeOutcome::Revoked => {},
        RevokeOutcome::Desktop => return Err(RelayHttpError::DesktopNotRevocable),
        RevokeOutcome::NotFound => return Err(RelayHttpError::NotFound),
    }
    state.hub.revoke(device);
    state.audit.record(&RelayAuditEvent::Revoke {
        user: desktop.user,
        device,
    });
    Ok(StatusCode::NO_CONTENT)
}
