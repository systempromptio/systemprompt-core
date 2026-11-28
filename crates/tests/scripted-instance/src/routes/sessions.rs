//! Sessions in every mode: the list with its state and mode filters and
//! paging, one session, its event stream as SSE with cursor resume, starting
//! a `Remote` session, mode availability and control.
//!
//! Control carries only steering and cancellation; a decision on a held
//! call goes through the approval decision route alone.

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event as SseEvent, Sse};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use futures_util::StreamExt;
use futures_util::stream;
use serde::Deserialize;
use serde_json::Value;
use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::{
    ClientSurface, ControlCommand, ControlSendRequest, ExecutionMode, ModeAvailability,
    ModeAvailabilityReport, ModeOffer, ModeUnavailable, RemoteIsolation, SessionCursor,
    SessionEvent, SessionListQuery, SessionPage, SessionProvenance, SessionState, SessionSummary,
    StartRemoteSessionRequest, StartRemoteSessionResponse,
};

use super::{refuse, session};
use crate::mobile::{RecordedControl, SessionScript};
use crate::state::{InstanceState, lock};

const LAST_EVENT_ID: &str = "last-event-id";
const DEFAULT_PAGE: u32 = 50;
const SURFACE: &str = "surface";

fn not_found() -> Response {
    refuse(StatusCode::NOT_FOUND, "the instance holds no such session")
}

fn parsed<T: for<'de> Deserialize<'de>>(value: &str) -> Option<T> {
    serde_json::from_value(Value::String(value.to_owned())).ok()
}

/// The list query read from repeated `states` and `modes` keys, a
/// `cursor` and a `limit`; an unknown key or value is refused.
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
            "cursor" => query.cursor = Some(value.clone()),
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
        .collect();
    matching.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let total = matching.len();
    let sessions: Vec<SessionSummary> = matching.into_iter().skip(offset).take(limit).collect();
    let next = offset.saturating_add(sessions.len());
    Json(SessionPage {
        sessions,
        next_cursor: (next < total).then(|| next.to_string()),
    })
    .into_response()
}

pub(crate) async fn read(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Path(context_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let held = lock(&state.mobile)
        .sessions
        .get(&context_id)
        .map(|held| held.script.summary.clone());
    held.map_or_else(not_found, |summary| Json(summary).into_response())
}

/// The one place a log entry becomes a stream item, so the item type can
/// change without touching the stream.
fn stream_item(event: &SessionEvent) -> SseEvent {
    let item = SseEvent::default().id(event.seq.0.to_string());
    match item.clone().json_data(event) {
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
    headers: HeaderMap,
    Path(context_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let after = match headers.get(LAST_EVENT_ID).map(|value| value.to_str()) {
        None => SessionCursor::default(),
        Some(Ok(text)) => match text.trim().parse::<u64>() {
            Ok(seq) => SessionCursor(seq),
            Err(_bad) => return refuse(StatusCode::BAD_REQUEST, "Last-Event-ID is not a cursor"),
        },
        Some(Err(_unreadable)) => {
            return refuse(StatusCode::BAD_REQUEST, "Last-Event-ID is not a cursor");
        },
    };
    let (items, hold_open) = {
        let mut mobile = lock(&state.mobile);
        let Some(held) = mobile.sessions.get_mut(&context_id) else {
            return not_found();
        };
        held.connections += 1;
        let remaining: Vec<SessionEvent> = held
            .script
            .log()
            .into_iter()
            .filter(|event| event.seq > after)
            .collect();
        let cut = held
            .script
            .drop_after
            .filter(|_first| held.connections == 1)
            .filter(|events| *events < remaining.len());
        let served: Vec<SseEvent> = remaining
            .iter()
            .take(cut.unwrap_or(remaining.len()))
            .map(stream_item)
            .collect();
        if cut.is_none() {
            held.delivered = true;
        }
        (served, cut.is_none() && held.script.hold_open)
    };
    let guard = OpenStream::open(&state);
    let tail = if hold_open {
        stream::pending().boxed()
    } else {
        stream::empty().boxed()
    };
    let events = stream::iter(items).chain(tail).map(move |item| {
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
        return refuse(StatusCode::FORBIDDEN, "the instance does not allow Remote sessions");
    }
    let context_id = start(&state, request.agent, request.prompt);
    Json(StartRemoteSessionResponse {
        context_id,
        mode: ExecutionMode::Remote,
        isolation: RemoteIsolation::Sandbox,
    })
    .into_response()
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

fn availability(state: &InstanceState, surface: ClientSurface, mode: ExecutionMode) -> ModeAvailability {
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
    headers: HeaderMap,
    Path(context_id): Path<String>,
    Json(request): Json<ControlSendRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    if matches!(
        request.command,
        ControlCommand::Approve { .. } | ControlCommand::Deny { .. }
    ) {
        return refuse(
            StatusCode::UNPROCESSABLE_ENTITY,
            "a decision goes through the approval decision route, not control",
        );
    }
    let mut mobile = lock(&state.mobile);
    let Some(held) = mobile.sessions.get_mut(&context_id) else {
        return not_found();
    };
    if matches!(request.command, ControlCommand::Cancel) {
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
