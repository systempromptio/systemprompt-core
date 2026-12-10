//! `GET /api/v1/sessions/{context_id}/stream`: the session's log as SSE of
//! [`ClientSessionEvent`]s.
//!
//! Opened fresh (no `Last-Event-ID`, no `?after=`), the stream first sends
//! the open snapshot: the `MESSAGES_SNAPSHOT` and, when there is one, the
//! `STATE_SNAPSHOT` of [`SessionDetail`], each with the snapshot's cursor as
//! its event id, then one `artifact_updated` per artifact the log holds up
//! to that cursor (`SessionService::artifact_replay`, at most
//! `ARTIFACT_REPLAY_LIMIT`, at the same id), then one `references_recorded`
//! holding what the session references up to that cursor when it references
//! anything (`SessionService::reference_replay`, at the same id), then every
//! event after that cursor. Resumed, it sends every event after the position named, so a
//! client that reconnects with the last id it saw sees no gap and no
//! duplicate. Between reads it waits for this
//! session's commit notification, with [`BACKSTOP`] as the re-read bound.
//! A turn's `RUN_FINISHED` does not end it: it reads on into the session's
//! next turn. Once the session is finished or released, the log is drained
//! once more, so an event committed just before that state is still sent,
//! and the stream ends with the `end` frame; a session whose state can no
//! longer be read for its owner ends the stream at once.
//! Each time the log is drained it sends a `presence` event (`offline` or
//! `online`) when the session's presence differs from the last one sent, so
//! a client follows a device-reported session's device going quiet and
//! coming back without reading the session again.
//!
//! [`SessionDetail`]: systemprompt_models::sessions::SessionDetail
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::convert::Infallible;

use axum::Extension;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::Stream;
use serde::Deserialize;
use systemprompt_agent_runs::notify::BACKSTOP;
use systemprompt_agent_runs::sessions::SESSION_EVENT_PAGE;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::{ClientSessionEvent, SessionCursor, SessionState, TurnIndex};
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;

use super::SessionsState;
use super::error::SessionsHttpError;

const EVENT_NAME: &str = "session_event";
const PRESENCE_NAME: &str = "presence";

const fn presence(offline: bool) -> &'static str {
    if offline { "offline" } else { "online" }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StreamQuery {
    after: Option<u64>,
}

const fn finished(state: SessionState) -> bool {
    matches!(
        state,
        SessionState::Completed
            | SessionState::Failed
            | SessionState::Cancelled
            | SessionState::Released
    )
}

fn sse(id: SessionCursor, event: &impl serde::Serialize) -> Option<Event> {
    match Event::default()
        .id(id.0.to_string())
        .event(EVENT_NAME)
        .json_data(event)
    {
        Ok(sse) => Some(sse),
        Err(error) => {
            tracing::warn!(%error, "session event not serialisable");
            None
        },
    }
}

async fn opening(
    state: &SessionsState,
    owner: &UserId,
    context_id: &ContextId,
    resume: Option<SessionCursor>,
) -> Result<(Vec<Event>, Option<SessionCursor>), SessionsHttpError> {
    if let Some(cursor) = resume {
        state.sessions.owned(owner, context_id).await?;
        return Ok((Vec::new(), Some(cursor)));
    }
    let detail = state.sessions.detail(owner, context_id).await?;
    let mut opening = Vec::new();
    if let Some(cursor) = detail.cursor {
        let messages = ClientSessionEvent {
            seq: cursor,
            turn: TurnIndex::default(),
            event: detail.messages,
        };
        opening.extend(sse(cursor, &messages));
        if let Some(snapshot) = detail.state {
            let state_event = ClientSessionEvent {
                seq: cursor,
                turn: TurnIndex::default(),
                event: snapshot,
            };
            opening.extend(sse(cursor, &state_event));
        }
        let replayed = state.sessions.artifact_replay(context_id, cursor).await?;
        opening.extend(replayed.iter().filter_map(|event| sse(cursor, event)));
        let references = state.sessions.reference_replay(context_id, cursor).await?;
        opening.extend(references.iter().filter_map(|event| sse(cursor, event)));
    }
    Ok((opening, detail.cursor))
}

pub(super) async fn session_stream(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(context_id): Path<String>,
    Query(query): Query<StreamQuery>,
    headers: HeaderMap,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, SessionsHttpError> {
    super::caller::not_a_role(&req_ctx)?;
    let context_id = ContextId::try_new(context_id)?;
    let owner = req_ctx.user_id().clone();
    let resume = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .or(query.after)
        .map(SessionCursor);
    let (opening, start) = opening(&state, &owner, &context_id, resume).await?;
    let mut wake = state.notifier.subscribe();
    let stream = async_stream::stream! {
        for event in opening {
            yield Ok(event);
        }
        let mut after = start;
        let mut offline = None;
        let mut closing = false;
        loop {
            let page = match state
                .sessions
                .client_events_after(&context_id, after, SESSION_EVENT_PAGE)
                .await
            {
                Ok(page) => page,
                Err(error) => {
                    tracing::error!(context_id = %context_id, %error, "session event stream failed");
                    yield Ok(Event::default().event("error").data("event read failed"));
                    return;
                }
            };
            let drained = page.len() < usize::try_from(SESSION_EVENT_PAGE).unwrap_or(usize::MAX);
            for event in page {
                after = Some(event.seq);
                if let Some(sse) = sse(event.seq, &event) {
                    yield Ok(sse);
                }
            }
            if drained {
                if closing {
                    yield Ok(Event::default().event("end").data(context_id.as_str()));
                    return;
                }
                let done = match state.sessions.owned(&owner, &context_id).await {
                    Ok(session) => {
                        let now_offline = session.summary.state == SessionState::Offline;
                        if offline != Some(now_offline) {
                            offline = Some(now_offline);
                            yield Ok(Event::default()
                                .event(PRESENCE_NAME)
                                .data(presence(now_offline)));
                        }
                        finished(session.summary.state)
                    },
                    Err(error) => {
                        tracing::error!(context_id = %context_id, %error, "session state read failed");
                        yield Ok(Event::default().event("end").data(context_id.as_str()));
                        return;
                    }
                };
                if done {
                    closing = true;
                    continue;
                }
                wait_for_wake(&mut wake, &context_id).await;
            }
        }
    };
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

async fn wait_for_wake(wake: &mut broadcast::Receiver<ContextId>, context_id: &ContextId) {
    let deadline = tokio::time::sleep(BACKSTOP);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            () = &mut deadline => break,
            received = wake.recv() => match received {
                Ok(id) if &id == context_id => break,
                Ok(_) => {},
                Err(RecvError::Lagged(_)) => break,
                Err(RecvError::Closed) => {
                    deadline.as_mut().await;
                    break;
                }
            },
        }
    }
}
