//! Reading one session stream: each frame by its event name, a dropped
//! connection resumed after the last cursor with the policy's backoff, and
//! the end of the stream.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use futures::StreamExt;
use futures::stream::BoxStream;
use reqwest::Method;
use sse_stream::{Sse, SseStream};
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::sessions::{ClientSessionEvent, SessionCursor, SessionEvent};
use tokio::sync::watch;
use url::Url;

use super::{
    END, EVENT_STREAM, LAST_EVENT_ID, SERVER_ERROR, SESSION_EVENT, SharedCursor, StreamPolicy,
};
use crate::phone::{PhoneClient, PhoneError, PhoneResult, ProtocolFailure, TransportFailure, send};
use crate::runs::served;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Frame {
    Event,
    End,
    ServerError,
    Other,
}

impl Frame {
    pub(super) fn of(sse: &Sse) -> Self {
        match sse.event.as_deref() {
            None | Some(SESSION_EVENT) => Self::Event,
            Some(END) => Self::End,
            Some(SERVER_ERROR) => Self::ServerError,
            Some(_other) => Self::Other,
        }
    }
}

pub(super) type SseEvents = BoxStream<'static, Result<Sse, sse_stream::Error>>;

pub(super) struct Consumer {
    pub(super) client: PhoneClient,
    pub(super) url: Url,
    pub(super) policy: StreamPolicy,
    pub(super) last: Option<SessionCursor>,
    pub(super) shared: Arc<SharedCursor>,
    pub(super) attempts: u32,
    pub(super) reconnects: watch::Sender<u32>,
    pub(super) events: Option<SseEvents>,
    pub(super) finished: bool,
}

impl Consumer {
    pub(super) async fn next(&mut self) -> Option<PhoneResult<ClientSessionEvent>> {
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

    pub(super) fn drop_connection(&mut self) {
        self.events = None;
    }

    pub(super) fn finish(&mut self, error: PhoneError) -> PhoneResult<ClientSessionEvent> {
        self.finished = true;
        self.events = None;
        Err(error)
    }

    pub(super) fn spend_attempt(&mut self) -> PhoneResult<()> {
        self.attempts = self.attempts.saturating_add(1);
        self.reconnects.send_replace(self.attempts);
        if self.attempts > self.policy.max_attempts {
            Err(PhoneError::Transport {
                kind: TransportFailure::StreamExhausted,
                source: None,
            })
        } else {
            Ok(())
        }
    }

    pub(super) fn accept(&mut self, sse: Sse) -> PhoneResult<Option<ClientSessionEvent>> {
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
        self.reconnects
            .send_if_modified(|attempts| std::mem::replace(attempts, 0) != 0);
        if is_terminal(&event.event) {
            self.finished = true;
            self.events = None;
        }
        Ok(Some(served(event.seq, event.turn, event.event)))
    }
}

pub(super) async fn connect(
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

pub(super) const fn is_terminal(event: &AgUiEvent) -> bool {
    matches!(
        event,
        AgUiEvent::RunFinished { .. } | AgUiEvent::RunError { .. }
    )
}
