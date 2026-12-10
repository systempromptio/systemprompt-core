//! `/v1/bridge/sessions`: a device's side of the local sessions it runs.
//!
//! The device uploads a session's log, reads back the engine changes of a
//! session it publishes and the index of the sessions it publishes, reads the
//! control queued for it after a cursor, and acknowledges what it applied. Each
//! route answers only a principal whose request presented a device credential
//! the gateway verifier checked against the same user; a bridge credential with
//! no device is refused with 403. The session service decides the rest: a
//! session another device or user runs is refused, and the queue read names
//! only this device's commands.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use serde::Deserialize;
use systemprompt_agent_runs::sessions::PublishingDevice;
use systemprompt_extension::router::GatewayPrincipal;
use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::{
    ControlAck, ControlBatch, DeviceEngineIndex, EngineChanges, PublishAck, PublishBatch,
};

use super::SessionsState;
use super::error::SessionsHttpError;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ControlQuery {
    after: Option<u64>,
}

fn publishing(principal: &GatewayPrincipal) -> Result<PublishingDevice<'_>, SessionsHttpError> {
    let device_id = principal.device_id().ok_or(SessionsHttpError::NoDevice)?;
    Ok(PublishingDevice {
        owner: principal.user_id(),
        device_id,
    })
}

pub(super) async fn ingest(
    Extension(principal): Extension<GatewayPrincipal>,
    State(state): State<SessionsState>,
    Path(context_id): Path<String>,
    Json(batch): Json<PublishBatch>,
) -> Result<Json<PublishAck>, SessionsHttpError> {
    let device = publishing(&principal)?;
    let context_id = ContextId::try_new(context_id)?;
    Ok(Json(
        state.sessions.ingest(device, &context_id, &batch).await?,
    ))
}

pub(super) async fn engine_changes(
    Extension(principal): Extension<GatewayPrincipal>,
    State(state): State<SessionsState>,
    Path(context_id): Path<String>,
) -> Result<Json<EngineChanges>, SessionsHttpError> {
    let device = publishing(&principal)?;
    let context_id = ContextId::try_new(context_id)?;
    Ok(Json(
        state
            .sessions
            .device_engine_changes(device, &context_id)
            .await?,
    ))
}

pub(super) async fn engine_index(
    Extension(principal): Extension<GatewayPrincipal>,
    State(state): State<SessionsState>,
) -> Result<Json<DeviceEngineIndex>, SessionsHttpError> {
    let device = publishing(&principal)?;
    Ok(Json(state.sessions.device_engine_index(device).await?))
}

pub(super) async fn controls(
    Extension(principal): Extension<GatewayPrincipal>,
    State(state): State<SessionsState>,
    Query(query): Query<ControlQuery>,
) -> Result<Json<ControlBatch>, SessionsHttpError> {
    let device = publishing(&principal)?;
    Ok(Json(
        state.sessions.device_controls(device, query.after).await?,
    ))
}

pub(super) async fn acknowledge(
    Extension(principal): Extension<GatewayPrincipal>,
    State(state): State<SessionsState>,
    Json(ack): Json<ControlAck>,
) -> Result<StatusCode, SessionsHttpError> {
    let device = publishing(&principal)?;
    state.sessions.acknowledge_controls(device, ack).await?;
    Ok(StatusCode::NO_CONTENT)
}
