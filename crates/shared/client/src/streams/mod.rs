//! Consuming a session's event stream with resume.
//!
//! [`PhoneClient::session_stream`] opens the session's server-sent event
//! stream and yields each event as a [`ClientSessionEvent`], in order. The
//! consumer tracks the cursor of the last event it yielded. When the
//! connection drops, ends before an `end` frame, or carries the server's
//! `error` frame, it reconnects after a
//! bounded, doubling backoff with `Last-Event-ID` set to that cursor: an
//! event at or before the cursor is never yielded twice, and an event that
//! does not follow the cursor is reported as a gap rather than passed on.
//!
//! [`SessionStream::reconnects`] reports, as it happens, how many consecutive
//! reconnects have been tried since the last event: it rises when a
//! connection drops and returns to zero with the next event, so a follower
//! can say the stream is reconnecting rather than guess it.
//!
//! The stream follows the session across its turns: a turn's `RUN_FINISHED`
//! or `RUN_ERROR` is yielded as the event that closes that turn, under its
//! turn index, and the stream reads on into the next turn. It ends after the
//! server's `end` frame, which a server sends once the session is finished
//! or released and its whole log has been sent, when it is dropped, or with
//! one error: a refused credential, a refusal, or a protocol failure is
//! yielded once and never retried; a transport failure is retried until the
//! [`StreamPolicy`] budget of consecutive attempts without an event is spent.
//! Dropping the stream cancels it and closes its connection. A stream of a
//! session that is not finished, including an idle or offline device
//! session, stays open across turns until it is.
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
use systemprompt_identifiers::ContextId;
use systemprompt_models::ApiPaths;
use systemprompt_models::sessions::{ClientSessionEvent, SessionCursor};
use tokio::sync::watch;

use crate::phone::{PhoneClient, PhoneResult};

mod consumer;
use consumer::Consumer;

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
    reconnects: watch::Receiver<u32>,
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

    #[must_use]
    pub fn reconnects(&self) -> watch::Receiver<u32> {
        self.reconnects.clone()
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
        let (reconnects, watching) = watch::channel(0);
        let consumer = Consumer {
            client: self.clone(),
            url,
            policy,
            last: after,
            shared: Arc::clone(&cursor),
            attempts: 0,
            reconnects,
            events: None,
            finished: false,
        };
        let inner = stream::unfold(consumer, |mut consumer| async move {
            consumer.next().await.map(|item| (item, consumer))
        })
        .boxed();
        Ok(SessionStream {
            inner,
            cursor,
            reconnects: watching,
        })
    }
}
