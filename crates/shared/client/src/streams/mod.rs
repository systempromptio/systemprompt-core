//! Consuming a session's event stream with resume.
//!
//! [`PhoneClient::session_stream`] opens the session's server-sent event
//! stream and yields each event as a [`ClientSessionEvent`], in order. The
//! consumer tracks the cursor of the last event it yielded. When the
//! connection drops, ends before a terminal event or an `end` frame, or
//! carries the server's `error` frame, it reconnects after a
//! bounded, doubling backoff with `Last-Event-ID` set to that cursor: an
//! event at or before the cursor is never yielded twice, and an event that
//! does not follow the cursor is reported as a gap rather than passed on.
//!
//! The stream ends after a terminal event (`RUN_FINISHED` or `RUN_ERROR`),
//! after the server's `end` frame, which a server sends once the session
//! is finished and its whole log has been sent, or with one error: a refused
//! credential, a refusal, or a protocol failure is yielded once and never
//! retried; a transport failure is retried until the [`StreamPolicy`] budget of
//! consecutive attempts without an event is spent. Dropping the stream cancels
//! it and closes its connection.
//!
//! A frame is read by its event name: `session_event` (or no name) is an
//! event, `end` ends the stream, `error` (the server failed to read the
//! log) is a drop, and a frame of any other name is skipped.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use futures::stream::{self, BoxStream};
use futures::{Stream, StreamExt};
use reqwest::Method;
use sse_stream::{Sse, SseStream};
use systemprompt_identifiers::ContextId;
use systemprompt_models::ApiPaths;
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::sessions::{ClientSessionEvent, SessionCursor, SessionEvent};
use url::Url;

use crate::phone::{PhoneClient, PhoneError, PhoneResult, ProtocolFailure, TransportFailure, send};
use crate::runs::served;

const CONTEXT_ID: &str = "context_id";
const LAST_EVENT_ID: &str = "last-event-id";
const EVENT_STREAM: &str = "text/event-stream";
const SESSION_EVENT: &str = "session_event";
const END: &str = "end";
const SERVER_ERROR: &str = "error";
const MAX_DOUBLINGS: u32 = 16;

/// How a dropped stream is resumed: the first delay, the largest delay, and
/// how many consecutive reconnects without an event are tried before the
/// stream gives up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamPolicy {
    pub initial_backoff: Duration,
    pub max_backoff: Duration,
    pub max_attempts: u32,
}

impl Default for StreamPolicy {
    fn default() -> Self {
        Self {
            initial_backoff: Duration::from_millis(250),
            max_backoff: Duration::from_secs(8),
            max_attempts: 8,
        }
    }
}

impl StreamPolicy {
    fn delay(&self, attempt: u32) -> Duration {
        let doublings = attempt.saturating_sub(1).min(MAX_DOUBLINGS);
        self.initial_backoff
            .saturating_mul(1u32 << doublings)
            .min(self.max_backoff)
    }
}

#[derive(Debug, Default)]
struct SharedCursor(AtomicU64);

impl SharedCursor {
    fn get(&self) -> Option<SessionCursor> {
        self.0
            .load(Ordering::Acquire)
            .checked_sub(1)
            .map(SessionCursor)
    }

    fn set(&self, cursor: SessionCursor) {
        self.0.store(cursor.0.saturating_add(1), Ordering::Release);
    }
}

/// A session's events, resumed across drops. See the module documentation.
pub struct SessionStream {
    inner: BoxStream<'static, PhoneResult<ClientSessionEvent>>,
    cursor: Arc<SharedCursor>,
}

impl std::fmt::Debug for SessionStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionStream")
            .field("cursor", &self.cursor.get())
            .finish_non_exhaustive()
    }
}

impl SessionStream {
    #[must_use]
    pub fn cursor(&self) -> Option<SessionCursor> {
        self.cursor.get()
    }
}

impl Stream for SessionStream {
    type Item = PhoneResult<ClientSessionEvent>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.inner.poll_next_unpin(cx)
    }
}

impl PhoneClient {
    pub fn session_stream(
        &self,
        context_id: &ContextId,
        after: Option<SessionCursor>,
    ) -> PhoneResult<SessionStream> {
        self.session_stream_with(context_id, after, StreamPolicy::default())
    }

    pub fn session_stream_with(
        &self,
        context_id: &ContextId,
        after: Option<SessionCursor>,
        policy: StreamPolicy,
    ) -> PhoneResult<SessionStream> {
        let url = self.url(
            ApiPaths::SESSION_STREAM_ROUTE,
            &[(CONTEXT_ID, context_id.as_str())],
        )?;
        let cursor = Arc::new(SharedCursor::default());
        if let Some(after) = after {
            cursor.set(after);
        }
        let consumer = Consumer {
            client: self.clone(),
            url,
            policy,
            last: after,
            shared: Arc::clone(&cursor),
            attempts: 0,
            events: None,
            finished: false,
        };
        let inner = stream::unfold(consumer, |mut consumer| async move {
            consumer.next().await.map(|item| (item, consumer))
        })
        .boxed();
        Ok(SessionStream { inner, cursor })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Frame {
    Event,
    End,
    ServerError,
    Other,
}

impl Frame {
    fn of(sse: &Sse) -> Self {
        match sse.event.as_deref() {
            None | Some(SESSION_EVENT) => Self::Event,
            Some(END) => Self::End,
            Some(SERVER_ERROR) => Self::ServerError,
            Some(_other) => Self::Other,
        }
    }
}

type SseEvents = BoxStream<'static, Result<Sse, sse_stream::Error>>;

struct Consumer {
    client: PhoneClient,
    url: Url,
    policy: StreamPolicy,
    last: Option<SessionCursor>,
    shared: Arc<SharedCursor>,
    attempts: u32,
    events: Option<SseEvents>,
    finished: bool,
}

impl Consumer {
    async fn next(&mut self) -> Option<PhoneResult<ClientSessionEvent>> {
        while !self.finished {
            let Some(events) = self.events.as_mut() else {
                if self.attempts > 0 {
                    let delay = self.policy.delay(self.attempts);
                    tracing::trace!(attempt = self.attempts, ?delay, cursor = ?self.last, "the session stream reconnects");
                    tokio::time::sleep(delay).await;
                }
                match connect(&self.client, &self.url, self.last).await {
                    Ok(events) => self.events = Some(events),
                    Err(error) if error.is_transient() => {
                        if let Err(spent) = self.spend_attempt() {
                            return Some(self.finish(spent));
                        }
                    },
                    Err(error) => return Some(self.finish(error)),
                }
                continue;
            };
            match events.next().await {
                Some(Ok(sse)) => match Frame::of(&sse) {
                    Frame::Event => match self.accept(sse) {
                        Ok(None) => {},
                        Ok(Some(event)) => return Some(Ok(event)),
                        Err(error) => return Some(self.finish(error)),
                    },
                    Frame::End => {
                        tracing::trace!(cursor = ?self.last, "the server ended the session stream");
                        self.finished = true;
                        self.drop_connection();
                    },
                    Frame::ServerError => {
                        tracing::trace!(cursor = ?self.last, data = ?sse.data, "the server failed the session stream");
                        self.drop_connection();
                        if let Err(spent) = self.spend_attempt() {
                            return Some(self.finish(spent));
                        }
                    },
                    Frame::Other => {},
                },
                Some(Err(error)) => {
                    tracing::trace!(%error, cursor = ?self.last, "the session stream body failed");
                    self.drop_connection();
                    if let Err(spent) = self.spend_attempt() {
                        return Some(self.finish(spent));
                    }
                },
                None => {
                    tracing::trace!(cursor = ?self.last, "the session stream body ended before a terminal event");
                    self.drop_connection();
                    if let Err(spent) = self.spend_attempt() {
                        return Some(self.finish(spent));
                    }
                },
            }
        }
        None
    }

    fn drop_connection(&mut self) {
        self.events = None;
    }

    fn finish(&mut self, error: PhoneError) -> PhoneResult<ClientSessionEvent> {
        self.finished = true;
        self.events = None;
        Err(error)
    }

    const fn spend_attempt(&mut self) -> PhoneResult<()> {
        self.attempts = self.attempts.saturating_add(1);
        if self.attempts > self.policy.max_attempts {
            Err(PhoneError::Transport {
                kind: TransportFailure::StreamExhausted,
                source: None,
            })
        } else {
            Ok(())
        }
    }

    fn accept(&mut self, sse: Sse) -> PhoneResult<Option<ClientSessionEvent>> {
        let Some(data) = sse.data else {
            return Ok(None);
        };
        let event: SessionEvent =
            serde_json::from_str(&data).map_err(|error| PhoneError::undecodable(&error))?;
        let seq = event.seq;
        if let Some(id) = sse.id
            && id.trim() != seq.0.to_string()
        {
            return Err(PhoneError::Protocol(ProtocolFailure::StreamIdMismatch {
                id,
                seq: seq.0,
            }));
        }
        if let Some(last) = self.last {
            if seq <= last {
                return Ok(None);
            }
            if seq != last.next() {
                return Err(PhoneError::Protocol(ProtocolFailure::StreamGap {
                    after: last.0,
                    got: seq.0,
                }));
            }
        }
        self.last = Some(seq);
        self.shared.set(seq);
        self.attempts = 0;
        if is_terminal(&event.event) {
            self.finished = true;
            self.events = None;
        }
        Ok(Some(served(event.seq, event.turn, event.event)))
    }
}

async fn connect(
    client: &PhoneClient,
    url: &Url,
    last: Option<SessionCursor>,
) -> PhoneResult<SseEvents> {
    let mut request = client
        .request(Method::GET, url.clone())
        .header(reqwest::header::ACCEPT, EVENT_STREAM);
    if let Some(last) = last {
        request = request.header(LAST_EVENT_ID, last.0.to_string());
    }
    let response = send(request).await?;
    Ok(SseStream::from_bytes_stream(response.bytes_stream()).boxed())
}

const fn is_terminal(event: &AgUiEvent) -> bool {
    matches!(
        event,
        AgUiEvent::RunFinished { .. } | AgUiEvent::RunError { .. }
    )
}
