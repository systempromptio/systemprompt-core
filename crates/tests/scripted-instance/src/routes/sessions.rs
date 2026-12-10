//! Sessions in every mode: the list with its state and mode filters and
//! paging, one session, its event stream as SSE with cursor resume, starting
//! a `Remote` session, mode availability and control. A `Remote` start whose
//! uploaded bundle names an upload the instance has not completed is refused
//! with 409.
//!
//! Control carries only steering and cancellation, which the contract type
//! itself enforces; a decision on a held call goes through the approval
//! decision route alone. The stream and the session read serve the client
//! projection of the log, with every tool-call argument redacted by
//! [`ScriptedRedaction`]; the raw log never leaves the instance.

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event as SseEvent, Sse};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::Utc;
use futures_util::{StreamExt, stream};
use serde::Deserialize;
use serde_json::Value;
use systemprompt_identifiers::{ContextId, ScheduledJobId};
use systemprompt_models::agui::{AgUiEvent, MessagesSnapshotPayload};
use systemprompt_models::sessions::{
    ClientControl, ClientSessionEvent, ClientSurface, ControlSendRequest, ExecutionMode,
    ModeAvailability, ModeAvailabilityReport, ModeOffer, ModeUnavailable, RemoteIsolation,
    SessionCursor, SessionDetail, SessionEvent, SessionListQuery, SessionOrigin, SessionPage,
    SessionProvenance, SessionState, SessionSummary, StartRemoteSessionRequest,
    StartRemoteSessionResponse, TurnIndex, WorkspaceSource,
};

use super::{refuse, session, unscripted};

/// The event name a session event is served under, as the instance's stream
/// names it.
const SESSION_EVENT: &str = "session_event";
/// The frame the instance's stream ends a finished session with, after its
/// whole log; its data is the session's context id.
const END_EVENT: &str = "end";
use crate::mobile::{RecordedControl, SessionScript};
use crate::redact::ScriptedRedaction;
use crate::state::{Admitted, InstanceState, lock};

const LAST_EVENT_ID: &str = "last-event-id";
const DEFAULT_PAGE: u32 = 50;
const SURFACE: &str = "surface";
const SESSION: &str = "session";

fn parsed<T: for<'de> Deserialize<'de>>(value: &str) -> Option<T> {
    serde_json::from_value(Value::String(value.to_owned())).ok()
}

/// The list query read from repeated `states` and `modes` keys, a
/// `cursor`, a `limit`, a `schedule` and an `origin`; an unknown key or value
/// is refused.
fn list_query(pairs: &[(String, String)]) -> Result<SessionListQuery, String> {
    let mut query = SessionListQuery::default();
    for (key, value) in pairs {
        match key.as_str() {
            "states" | "state" => query
                .states
                .push(parsed(value).ok_or_else(|| format!("unknown session state {value:?}"))?),
            "modes" | "mode" => query
                .modes
                .push(parsed(value).ok_or_else(|| format!("unknown execution mode {value:?}"))?),
            "archived" => {
                query.archived = value
                    .parse()
                    .map_err(|_bad| format!("archived is true or false, not {value:?}"))?;
            },
            "cursor" => query.cursor = Some(value.clone()),
            "schedule" => query.schedule = Some(ScheduledJobId::new(value.clone())),
            "origin" => {
                query.origin =
                    Some(parsed(value).ok_or_else(|| format!("unknown session origin {value:?}"))?);
            },
            "limit" => {
                query.limit = Some(
                    value
                        .parse()
                        .map_err(|_bad| format!("the limit {value:?} is not a number"))?,
                );
            },
            other => return Err(format!("the session list takes no key {other:?}")),
        }
    }
    Ok(query)
}

pub(crate) async fn list(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let query = match list_query(&pairs) {
        Ok(query) => query,
        Err(message) => return refuse(StatusCode::BAD_REQUEST, &message),
    };
    let offset = match query.cursor.as_deref().map(str::parse::<usize>) {
        None => 0,
        Some(Ok(offset)) => offset,
        Some(Err(_bad)) => return refuse(StatusCode::BAD_REQUEST, "the cursor is not this list's"),
    };
    let limit = usize::try_from(query.limit.unwrap_or(DEFAULT_PAGE).max(1)).unwrap_or(usize::MAX);
    let mut matching: Vec<SessionSummary> = lock(&state.mobile)
        .sessions
        .values()
        .map(|held| held.script.summary.clone())
        .filter(|summary| query.states.is_empty() || query.states.contains(&summary.state))
        .filter(|summary| query.modes.is_empty() || query.modes.contains(&summary.mode))
        .filter(|summary| summary.archived == query.archived)
        .filter(|summary| match (&query.schedule, &summary.provenance) {
            (None, _) => true,
            (Some(wanted), SessionProvenance::Schedule { schedule_id }) => schedule_id == wanted,
            (Some(_), _) => false,
        })
        .filter(|summary| match query.origin {
            None => true,
            Some(origin) => {
                matches!(summary.provenance, SessionProvenance::Schedule { .. })
                    == (origin == SessionOrigin::Schedule)
            },
        })
        .collect();
    matching.sort_by_key(|summary| std::cmp::Reverse(summary.created_at));
    let total = matching.len();
    let sessions: Vec<SessionSummary> = matching.into_iter().skip(offset).take(limit).collect();
    let next = offset.saturating_add(sessions.len());
    Json(SessionPage {
        sessions,
        next_cursor: (next < total).then(|| next.to_string()),
    })
    .into_response()
}

/// What a client opens a session from: its summary, the last messages and
/// state snapshots of the log through the client projection, and the
/// cursor of the last event. A log with no messages snapshot is opened
/// from an empty one dated at the summary's last update.
fn detail(script: &SessionScript) -> SessionDetail {
    let log = script.log();
    let cursor = log.last().map(|event| event.seq);
    let latest = |wanted: fn(&AgUiEvent) -> bool| {
        log.iter().rev().find(|event| wanted(&event.event)).cloned()
    };
    let messages = latest(|event| matches!(event, AgUiEvent::MessagesSnapshot { .. }))
        .unwrap_or_else(|| SessionEvent {
            seq: cursor.unwrap_or_default(),
            turn: TurnIndex::default(),
            event: AgUiEvent::MessagesSnapshot {
                timestamp: script.summary.updated_at,
                payload: MessagesSnapshotPayload {
                    messages: Vec::new(),
                },
            },
        });
    let state = latest(|event| matches!(event, AgUiEvent::StateSnapshot { .. }));
    SessionDetail {
        summary: script.summary.clone(),
        messages: ClientSessionEvent::project(messages, &ScriptedRedaction).event,
        state: state.map(|event| ClientSessionEvent::project(event, &ScriptedRedaction).event),
        cursor,
        references: Vec::new(),
    }
}

pub(crate) async fn read(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(context_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let held = lock(&state.mobile)
        .sessions
        .get(&context_id)
        .map(|held| detail(&held.script));
    held.map_or_else(
        || unscripted(&state, &admitted, SESSION, &context_id),
        |detail| Json(detail).into_response(),
    )
}

/// The one place a log entry becomes a stream item: the client projection
/// of the raw entry, never the entry itself.
fn stream_item(event: SessionEvent) -> SseEvent {
    let item = SseEvent::default()
        .id(event.seq.0.to_string())
        .event(SESSION_EVENT);
    let projected = ClientSessionEvent::project(event, &ScriptedRedaction);
    match item.clone().json_data(&projected) {
        Ok(item) => item,
        Err(error) => {
            tracing::error!(%error, "a scripted session event does not serialise");
            item.comment("unserialisable event")
        },
    }
}

/// Counts an open stream for as long as it lives, so a raised notification
/// knows whether a foreground stream would deliver it.
struct OpenStream(Arc<InstanceState>);

impl OpenStream {
    fn open(state: &Arc<InstanceState>) -> Self {
        state.open_streams.fetch_add(1, Ordering::SeqCst);
        Self(Arc::clone(state))
    }
}

impl Drop for OpenStream {
    fn drop(&mut self) {
        self.0.open_streams.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(crate) async fn stream(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(context_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let after = match headers.get(LAST_EVENT_ID).map(|value| value.to_str()) {
        None => None,
        Some(Ok(text)) => match text.trim().parse::<u64>() {
            Ok(seq) => Some(SessionCursor(seq)),
            Err(_bad) => return refuse(StatusCode::BAD_REQUEST, "Last-Event-ID is not a cursor"),
        },
        Some(Err(_unreadable)) => {
            return refuse(StatusCode::BAD_REQUEST, "Last-Event-ID is not a cursor");
        },
    };
    let (items, hold_open, ends, delay) = {
        let mut mobile = lock(&state.mobile);
        let Some(held) = mobile.sessions.get_mut(&context_id) else {
            drop(mobile);
            return unscripted(&state, &admitted, SESSION, &context_id);
        };
        held.connections += 1;
        let delay = held
            .script
            .drop_after
            .and(held.script.reconnect_delay_ms)
            .filter(|_later| held.connections > 1);
        let remaining: Vec<SessionEvent> = held
            .script
            .log()
            .into_iter()
            .filter(|event| after.is_none_or(|after| event.seq > after))
            .collect();
        let cut = held
            .script
            .drop_after
            .filter(|_first| held.connections == 1)
            .filter(|events| *events < remaining.len());
        let served: Vec<SseEvent> = remaining
            .into_iter()
            .take(cut.unwrap_or(usize::MAX))
            .map(stream_item)
            .collect();
        if cut.is_none() {
            held.delivered = true;
        }
        let whole = cut.is_none();
        let finished = matches!(
            held.script.summary.state,
            SessionState::Completed
                | SessionState::Failed
                | SessionState::Cancelled
                | SessionState::Released
        );
        (
            served,
            whole && held.script.hold_open,
            whole && !held.script.hold_open && finished,
            delay,
        )
    };
    if let Some(millis) = delay {
        tokio::time::sleep(std::time::Duration::from_millis(millis)).await;
    }
    let end = ends.then(|| {
        SseEvent::default()
            .event(END_EVENT)
            .data(context_id.as_str())
    });
    let guard = OpenStream::open(&state);
    let tail = if hold_open {
        stream::pending().boxed()
    } else {
        stream::empty().boxed()
    };
    let events = stream::iter(items.into_iter().chain(end))
        .chain(tail)
        .map(move |item| {
            let _open = &guard;
            Ok::<_, Infallible>(item)
        });
    Sse::new(events).into_response()
}

pub(crate) async fn start_remote(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Json(request): Json<StartRemoteSessionRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    if !state.mode_policy.allows(ExecutionMode::Remote) {
        return refuse(
            StatusCode::FORBIDDEN,
            "the instance does not allow Remote sessions",
        );
    }
    if let WorkspaceSource::UploadedBundle { upload_ids } = &request.workspace
        && !completed(&state, upload_ids)
    {
        return refuse(
            StatusCode::CONFLICT,
            "a workspace upload is not one the instance completed",
        );
    }
    let agent = request
        .agent
        .unwrap_or_else(|| systemprompt_identifiers::AgentName::new("build"));
    let context_id = start(&state, agent, request.prompt);
    Json(StartRemoteSessionResponse {
        context_id,
        mode: ExecutionMode::Remote,
        isolation: RemoteIsolation::Sandbox,
    })
    .into_response()
}

/// Every upload a bundle names is held and completed.
fn completed(state: &InstanceState, upload_ids: &[String]) -> bool {
    let mobile = lock(&state.mobile);
    upload_ids.iter().all(|id| {
        mobile
            .uploads
            .values()
            .any(|upload| upload.upload_id.as_str() == id && upload.blob_ref.is_some())
    })
}

/// Holds a new running `Remote` session written by the instance, titled by
/// its prompt, with an empty log.
pub(crate) fn start(
    state: &InstanceState,
    agent: systemprompt_identifiers::AgentName,
    prompt: String,
) -> ContextId {
    let context_id = ContextId::generate();
    let now = Utc::now();
    lock(&state.mobile).hold(SessionScript::new(SessionSummary {
        context_id: context_id.clone(),
        title: prompt,
        agent,
        mode: ExecutionMode::Remote,
        provenance: SessionProvenance::Instance,
        state: SessionState::Running,
        pending_approvals: 0,
        archived: false,
        created_at: now,
        updated_at: now,
    }));
    context_id
}

pub(crate) async fn modes(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let surface = match pairs.iter().find(|(key, _)| key == SURFACE) {
        None => ClientSurface::Phone,
        Some((_, value)) => match parsed(value) {
            Some(surface) => surface,
            None => return refuse(StatusCode::BAD_REQUEST, "unknown client surface"),
        },
    };
    let modes = ExecutionMode::ALL
        .into_iter()
        .map(|mode| ModeOffer {
            mode,
            availability: availability(&state, surface, mode),
        })
        .collect();
    Json(ModeAvailabilityReport { surface, modes }).into_response()
}

fn availability(
    state: &InstanceState,
    surface: ClientSurface,
    mode: ExecutionMode,
) -> ModeAvailability {
    let unavailable = |reason| ModeAvailability::Unavailable { reason };
    if mode.is_local() && matches!(surface, ClientSurface::Phone | ClientSurface::Web) {
        unavailable(ModeUnavailable::NotOnThisSurface)
    } else if !state.mode_policy.allows(mode) {
        unavailable(ModeUnavailable::DisabledByInstance)
    } else {
        ModeAvailability::Available
    }
}

pub(crate) async fn control(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(context_id): Path<String>,
    Json(request): Json<ControlSendRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut mobile = lock(&state.mobile);
    let Some(held) = mobile.sessions.get_mut(&context_id) else {
        drop(mobile);
        return unscripted(&state, &admitted, SESSION, &context_id);
    };
    if matches!(request.command, ClientControl::Cancel) {
        held.script.summary.state = SessionState::Cancelled;
        held.script.summary.updated_at = Utc::now();
    }
    let context_id = held.script.summary.context_id.clone();
    mobile.controls.push(RecordedControl {
        context_id,
        command: request.command,
    });
    drop(mobile);
    StatusCode::ACCEPTED.into_response()
}
