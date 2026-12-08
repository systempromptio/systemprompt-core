//! [`DocumentLiveStream`]: a document's live channel
//! (`GET /api/v1/documents/{document_id}/live`) read as
//! [`DocumentLiveEvent`]s, as the Drive client reads it.
//!
//! The channel is server-sent events. Revisions and proposal transitions are
//! handed on; every other event is skipped. A channel that drops, or cannot
//! be reached for a transient reason, is opened again after a backoff that
//! doubles from one second to thirty, with `Last-Event-ID` set to the last
//! event id it saw; the backoff starts over once a channel opens. A refusal
//! or `document.live.closed` ends the stream. Opening it the first time
//! answers a refusal as the error.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use futures::StreamExt;
use futures::stream::BoxStream;
use reqwest::Method;
use reqwest::header::ACCEPT;
use sse_stream::{Sse, SseStream};
use systemprompt_identifiers::DocumentId;
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::DocumentLiveClosedEvent;
use systemprompt_models::documents::client::DocumentLiveEvent;
use url::Url;

use crate::phone::{PhoneClient, PhoneResult, send};

const DOCUMENT_ID: &str = "document_id";
const EVENT_STREAM: &str = "text/event-stream";
const LAST_EVENT_ID: &str = "last-event-id";
pub(super) const FIRST_BACKOFF: Duration = Duration::from_secs(1);
pub(super) const MAX_BACKOFF: Duration = Duration::from_secs(30);

pub(super) type SseEvents = BoxStream<'static, Result<Sse, sse_stream::Error>>;

/// The live events of one document; `next` answers `None` once the stream
/// has ended.
pub struct DocumentLiveStream {
    client: PhoneClient,
    url: Url,
    last_event_id: Option<String>,
    events: Option<SseEvents>,
    backoff: Duration,
    finished: bool,
}

impl std::fmt::Debug for DocumentLiveStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DocumentLiveStream")
            .field("last_event_id", &self.last_event_id)
            .field("finished", &self.finished)
            .finish_non_exhaustive()
    }
}

impl PhoneClient {
    pub async fn follow_document(&self, id: &DocumentId) -> PhoneResult<DocumentLiveStream> {
        let url = self.url(ApiPaths::DOCUMENT_LIVE_ROUTE, &[(DOCUMENT_ID, id.as_str())])?;
        let events = match connect(self, &url, None).await {
            Ok(events) => Some(events),
            Err(error) if error.is_transient() => {
                tracing::debug!(error = %error, "the live channel is unreachable; retrying");
                None
            },
            Err(error) => return Err(error),
        };
        Ok(DocumentLiveStream {
            client: self.clone(),
            url,
            last_event_id: None,
            events,
            backoff: FIRST_BACKOFF,
            finished: false,
        })
    }
}

impl DocumentLiveStream {
    pub async fn next(&mut self) -> Option<DocumentLiveEvent> {
        while !self.finished {
            let Some(events) = self.events.as_mut() else {
                self.reopen().await;
                continue;
            };
            match events.next().await {
                Some(Ok(sse)) => {
                    if let Some(event) = self.accept(sse) {
                        return Some(event);
                    }
                },
                Some(Err(error)) => {
                    tracing::debug!(error = %error, "the live channel dropped");
                    self.events = None;
                },
                None => self.events = None,
            }
        }
        None
    }

    async fn reopen(&mut self) {
        tokio::time::sleep(self.backoff).await;
        match connect(&self.client, &self.url, self.last_event_id.as_deref()).await {
            Ok(events) => {
                self.backoff = FIRST_BACKOFF;
                self.events = Some(events);
            },
            Err(error) if error.is_transient() => {
                tracing::debug!(error = %error, "the live channel is unreachable; retrying");
                self.backoff = self.backoff.saturating_mul(2).min(MAX_BACKOFF);
            },
            Err(error) => {
                tracing::debug!(error = %error, "the live channel was refused; the stream ends");
                self.finished = true;
            },
        }
    }

    fn accept(&mut self, sse: Sse) -> Option<DocumentLiveEvent> {
        if sse.id.is_some() {
            self.last_event_id = sse.id;
        }
        let name = sse.event.unwrap_or_default();
        if name == DocumentLiveClosedEvent::NAME {
            self.finished = true;
            self.events = None;
            return None;
        }
        let data = sse.data.unwrap_or_default();
        match DocumentLiveEvent::decode(&name, &data) {
            DocumentLiveEvent::Other => None,
            event => Some(event),
        }
    }
}

pub(super) async fn connect(
    client: &PhoneClient,
    url: &Url,
    last_event_id: Option<&str>,
) -> PhoneResult<SseEvents> {
    let mut request = client
        .request(Method::GET, url.clone())
        .header(ACCEPT, EVENT_STREAM);
    if let Some(id) = last_event_id {
        request = request.header(LAST_EVENT_ID, id);
    }
    let response = send(request).await?;
    Ok(SseStream::from_bytes_stream(response.bytes_stream()).boxed())
}
