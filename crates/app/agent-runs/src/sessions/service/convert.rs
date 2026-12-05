//! The record's text columns and the wire values they hold: states,
//! isolation and provenance as stored, cursors and turns, and the custom
//! events a session records.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use serde::de::{DeserializeOwned, IntoDeserializer};
use systemprompt_identifiers::{CallId, ContextId, DeviceId, ScheduledJobId};
use systemprompt_models::agui::{AgUiEvent, AgUiEventType, CustomPayload, GenericCustomPayload};
use systemprompt_models::sessions::{
    RemoteIsolation, SessionCursor, SessionCustomEvent, SessionEvent, SessionEventName,
    SessionProvenance, SessionState, SessionSummary, TurnIndex,
};

use super::super::error::{SessionsError, SessionsResult};
use super::super::repository::SessionRow;
use super::super::repository::events::EventRow;

pub(crate) fn parse_text<T: DeserializeOwned>(
    column: &'static str,
    raw: &str,
) -> SessionsResult<T> {
    let text: serde::de::value::StrDeserializer<'_, serde::de::value::Error> =
        raw.into_deserializer();
    T::deserialize(text).map_err(|_unparsable| SessionsError::Corrupt {
        column,
        value: raw.to_owned(),
    })
}

pub(crate) const fn state_str(state: SessionState) -> &'static str {
    match state {
        SessionState::Running => "running",
        SessionState::AwaitingApproval => "awaiting_approval",
        SessionState::Idle => "idle",
        SessionState::Offline => "offline",
        SessionState::Completed => "completed",
        SessionState::Failed => "failed",
        SessionState::Cancelled => "cancelled",
        SessionState::Released => "released",
    }
}

pub(super) const fn isolation_str(isolation: RemoteIsolation) -> &'static str {
    match isolation {
        RemoteIsolation::Sandbox => "sandbox",
        RemoteIsolation::Container => "container",
        RemoteIsolation::MicroVm => "micro_vm",
    }
}

pub(super) const fn provenance_str(provenance: &SessionProvenance) -> &'static str {
    match provenance {
        SessionProvenance::Instance => "instance",
        SessionProvenance::Device { .. } => "device",
        SessionProvenance::Schedule { .. } => "schedule",
    }
}

pub(crate) fn is_live(state: &str) -> bool {
    state == state_str(SessionState::Running) || state == state_str(SessionState::AwaitingApproval)
}

pub(crate) fn instance_kept(provenance: &str) -> bool {
    matches!(provenance, "instance" | "schedule")
}

pub(super) fn provenance_of(
    context_id: &ContextId,
    provenance: &str,
    device_id: Option<&DeviceId>,
    schedule_id: Option<&ScheduledJobId>,
) -> SessionsResult<SessionProvenance> {
    match (provenance, device_id, schedule_id) {
        ("instance", None, None) => Ok(SessionProvenance::Instance),
        ("device", Some(device_id), None) => Ok(SessionProvenance::Device {
            device_id: device_id.clone(),
        }),
        ("schedule", None, Some(schedule_id)) => Ok(SessionProvenance::Schedule {
            schedule_id: schedule_id.clone(),
        }),
        _ => Err(SessionsError::Corrupt {
            column: "session_records.provenance",
            value: format!("{provenance} for {context_id}"),
        }),
    }
}

pub(crate) fn summary_of(row: &SessionRow) -> SessionsResult<SessionSummary> {
    Ok(SessionSummary {
        context_id: row.context_id.clone(),
        title: row.title.clone(),
        agent: row.agent_name.clone(),
        mode: parse_text("session_records.mode", &row.mode)?,
        provenance: provenance_of(
            &row.context_id,
            &row.provenance,
            row.device_id.as_ref(),
            row.schedule_id.as_ref(),
        )?,
        state: presented_state(row)?,
        pending_approvals: u32::try_from(row.pending_approvals).unwrap_or(u32::MAX),
        archived: row.archived,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

fn presented_state(row: &SessionRow) -> SessionsResult<SessionState> {
    let stored: SessionState = parse_text("session_records.state", &row.state)?;
    let live = matches!(
        stored,
        SessionState::Running | SessionState::AwaitingApproval | SessionState::Idle
    );
    Ok(if row.device_offline && live {
        SessionState::Offline
    } else {
        stored
    })
}

pub(super) fn position(cursor: SessionCursor) -> SessionsResult<i64> {
    i64::try_from(cursor.0)
        .map_err(|_overflow| SessionsError::CursorOutOfRange { position: cursor.0 })
}

pub(super) fn cursor_of(seq: i64) -> SessionsResult<SessionCursor> {
    u64::try_from(seq)
        .map(SessionCursor)
        .map_err(|_negative| SessionsError::Corrupt {
            column: "session_events.seq",
            value: seq.to_string(),
        })
}

pub(super) fn turn_of(turn: i32) -> TurnIndex {
    TurnIndex(u32::try_from(turn).unwrap_or(0))
}

pub(super) fn custom_name_of(event: &AgUiEvent) -> Option<String> {
    let AgUiEvent::Custom { payload, .. } = event else {
        return None;
    };
    Some(match payload.as_ref() {
        CustomPayload::Artifact(_) => "artifact".to_owned(),
        CustomPayload::ExecutionStep(_) => "execution_step".to_owned(),
        CustomPayload::SkillLoaded(_) => "skill_loaded".to_owned(),
        CustomPayload::Generic(generic) => generic.name.clone(),
    })
}

#[must_use]
pub fn instance_only(event: &AgUiEvent) -> bool {
    matches!(
        event.event_type(),
        AgUiEventType::StateSnapshot | AgUiEventType::MessagesSnapshot
    ) || custom_name_of(event).is_some_and(|name| SessionEventName::is_reserved(&name))
}

pub(super) fn reserved_custom(event: &AgUiEvent) -> Option<(String, Option<CallId>)> {
    let AgUiEvent::Custom { payload, .. } = event else {
        return None;
    };
    let CustomPayload::Generic(generic) = payload.as_ref() else {
        return None;
    };
    if !SessionEventName::is_reserved(&generic.name) {
        return None;
    }
    let call = serde_json::to_value(generic)
        .and_then(serde_json::from_value::<SessionCustomEvent>)
        .ok()
        .and_then(|custom| custom.held_call().cloned());
    Some((generic.name.clone(), call))
}

pub(crate) fn custom_event(custom: &SessionCustomEvent) -> SessionsResult<AgUiEvent> {
    let payload: GenericCustomPayload = serde_json::from_value(serde_json::to_value(custom)?)?;
    Ok(AgUiEvent::Custom {
        timestamp: Utc::now(),
        payload: Box::new(CustomPayload::Generic(payload)),
    })
}

pub(super) struct PendingEvent {
    pub(super) row: EventRow,
    pub(super) event: AgUiEvent,
}

pub(super) fn pending_event(event: &SessionEvent) -> SessionsResult<PendingEvent> {
    Ok(PendingEvent {
        row: EventRow {
            seq: position(event.seq)?,
            turn: i32::try_from(event.turn.0).map_err(|_overflow| SessionsError::Corrupt {
                column: "session_events.turn",
                value: event.turn.0.to_string(),
            })?,
            event_type: event.event.event_type().as_str().to_owned(),
            custom_name: custom_name_of(&event.event),
            event: serde_json::to_value(&event.event)?,
        },
        event: event.event.clone(),
    })
}
