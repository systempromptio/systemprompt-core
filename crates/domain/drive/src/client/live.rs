//! [`DocumentLive`]: a document's live channel
//! (`GET /api/v1/documents/{id}/live`) read as [`DocumentLiveEvent`]s.
//!
//! The channel is server-sent events. A task owned by the [`DocumentLive`]
//! reads it and hands on the revisions and proposal transitions; every other
//! event is dropped. A channel that drops or cannot be reached is opened
//! again after a backoff that doubles from one second to thirty, resuming
//! from the last event id it saw; the backoff starts over once a channel
//! opens. A refusal (no access, no such document, a credential the instance
//! refuses after one fresh mint) or `document.live.closed` ends the stream.
//! Dropping the [`DocumentLive`] stops the task.
//!
//! [`DriveClient::live_mine`] reads the caller's own AG-UI stream
//! (`GET /api/v1/stream/agui`) the same way, handing on only its
//! `document.*` events (shares, access requests, ownership transfers), each
//! read with [`DocumentLiveEvent::from_personal_frame`]. That stream has no
//! closing event and no event ids: it reopens from the live point and ends
//! only on a refusal or when the [`DocumentLive`] is dropped.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use reqwest::header::ACCEPT;
use systemprompt_device::client::{ClientError, TransportFailure, with_jwt};
use systemprompt_identifiers::{DocumentId, headers};
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::DocumentLiveClosedEvent;
use systemprompt_models::documents::client::DocumentLiveEvent;
use systemprompt_traits::OwnedTask;
use tokio::sync::mpsc;
use url::Url;

use super::DriveClient;
use super::frames::{Frame, FrameParser};
use crate::error::{DriveError, classify};
use crate::http::refusal;

const LIVE: &str = "GET /api/v1/documents/{id}/live";
const MINE: &str = "GET /api/v1/stream/agui";
const FIRST_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const BUFFER: usize = 64;
const LAST_EVENT_ID: &str = "last-event-id";

/// The live events of one document; `next` answers `None` once the stream
/// has ended.
#[derive(Debug)]
pub struct DocumentLive {
    events: mpsc::Receiver<DocumentLiveEvent>,
    _task: OwnedTask<()>,
}

impl DocumentLive {
    pub async fn next(&mut self) -> Option<DocumentLiveEvent> {
        self.events.recv().await
    }
}

enum Ended {
    Finished,
    Dropped,
}

#[derive(Debug, Clone, Copy)]
enum Channel {
    Document,
    Person,
}

enum Read {
    Event(DocumentLiveEvent),
    Skip,
    Closed,
}

impl Channel {
    const fn endpoint(self) -> &'static str {
        match self {
            Self::Document => LIVE,
            Self::Person => MINE,
        }
    }

    fn read(self, frame: &Frame) -> Read {
        match self {
            Self::Document => {
                if frame.event == DocumentLiveClosedEvent::NAME {
                    return Read::Closed;
                }
                match DocumentLiveEvent::decode(&frame.event, &frame.data) {
                    DocumentLiveEvent::Other => Read::Skip,
                    event => Read::Event(event),
                }
            },
            Self::Person => {
                DocumentLiveEvent::from_personal_frame(&frame.data).map_or(Read::Skip, Read::Event)
            },
        }
    }
}

impl DriveClient {
    pub fn live(&self, id: &DocumentId) -> Result<DocumentLive, DriveError> {
        let url = self.document_url(id, &["live"])?;
        Ok(self.spawn_live(url, Channel::Document))
    }

    pub fn live_mine(&self) -> Result<DocumentLive, DriveError> {
        let url = self.url(ApiPaths::STREAM_AGUI, &[])?;
        Ok(self.spawn_live(url, Channel::Person))
    }

    fn spawn_live(&self, url: Url, channel: Channel) -> DocumentLive {
        let (sender, events) = mpsc::channel(BUFFER);
        let client = self.clone();
        let task = OwnedTask::spawn("drive-document-live", async move {
            client.follow_live(url, channel, sender).await;
        });
        DocumentLive {
            events,
            _task: task,
        }
    }

    async fn follow_live(
        &self,
        url: Url,
        channel: Channel,
        sender: mpsc::Sender<DocumentLiveEvent>,
    ) {
        let endpoint = channel.endpoint();
        let mut backoff = FIRST_BACKOFF;
        let mut last_event_id: Option<String> = None;
        loop {
            match self
                .open_live(&url, endpoint, last_event_id.as_deref())
                .await
            {
                Ok(response) => {
                    backoff = FIRST_BACKOFF;
                    if matches!(
                        relay(response, channel, &sender, &mut last_event_id).await,
                        Ended::Finished
                    ) {
                        return;
                    }
                },
                Err(error) if !error.is_transient() => {
                    tracing::debug!(endpoint, error = %error, "the live channel was refused; the stream ends");
                    return;
                },
                Err(error) => {
                    tracing::debug!(endpoint, error = %error, "the live channel is unreachable; retrying");
                },
            }
            if sender.is_closed() {
                return;
            }
            tokio::time::sleep(backoff).await;
            backoff = backoff.saturating_mul(2).min(MAX_BACKOFF);
        }
    }

    async fn open_live(
        &self,
        url: &Url,
        endpoint: &'static str,
        last_event_id: Option<&str>,
    ) -> Result<reqwest::Response, DriveError> {
        let http = self.inner.http.reqwest();
        let response = with_jwt(&*self.inner.credentials, |jwt| async move {
            let mut request = http
                .get(url.clone())
                .bearer_auth(jwt.expose())
                .header(ACCEPT, "text/event-stream")
                .header(headers::CLIENT_KIND, self.inner.http.host().as_str());
            if let Some(id) = last_event_id {
                request = request.header(LAST_EVENT_ID, id);
            }
            let response = request
                .send()
                .await
                .map_err(|error| transport(endpoint, error))?;
            if response.status().as_u16() == 401 {
                // Why: discard-ok: a refusal whose body does not arrive is still a refusal.
                let body = response.bytes().await.unwrap_or_default();
                return Err(refusal(endpoint, &body));
            }
            Ok(response)
        })
        .await?;
        let status = response.status().as_u16();
        if status == 200 {
            return Ok(response);
        }
        let headers = response.headers().clone();
        // Why: discard-ok: an unread refusal body classifies by status.
        let body = response.bytes().await.unwrap_or_default();
        Err(classify(endpoint, status, &headers, &body))
    }
}

async fn relay(
    mut response: reqwest::Response,
    channel: Channel,
    sender: &mpsc::Sender<DocumentLiveEvent>,
    last_event_id: &mut Option<String>,
) -> Ended {
    let mut parser = FrameParser::default();
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => return Ended::Dropped,
            Err(error) => {
                tracing::debug!(endpoint = channel.endpoint(), error = %error.without_url(), "the live channel dropped");
                return Ended::Dropped;
            },
        };
        let Some(frames) = parser.push(&chunk) else {
            tracing::debug!(
                endpoint = channel.endpoint(),
                "a live frame passed its size limit; reopening"
            );
            return Ended::Dropped;
        };
        for frame in frames {
            let decoded = match channel.read(&frame) {
                Read::Closed => return Ended::Finished,
                Read::Skip => None,
                Read::Event(event) => Some(event),
            };
            if frame.id.is_some() {
                *last_event_id = frame.id;
            }
            let Some(decoded) = decoded else {
                continue;
            };
            if sender.send(decoded).await.is_err() {
                return Ended::Finished;
            }
        }
    }
}

fn transport(endpoint: &'static str, error: reqwest::Error) -> ClientError {
    ClientError::Unreachable {
        endpoint,
        cause: TransportFailure::Request(error.without_url()),
    }
}
