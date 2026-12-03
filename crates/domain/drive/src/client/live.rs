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
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use reqwest::header::ACCEPT;
use systemprompt_device::client::{ClientError, TransportFailure, with_jwt};
use systemprompt_identifiers::{DocumentId, headers};
use systemprompt_models::bridge::host::HostKind;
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

impl DriveClient {
    pub fn live(&self, id: &DocumentId) -> Result<DocumentLive, DriveError> {
        let url = self.document_url(id, &["live"])?;
        let (sender, events) = mpsc::channel(BUFFER);
        let client = self.clone();
        let task = OwnedTask::spawn("drive-document-live", async move {
            client.follow_live(url, sender).await;
        });
        Ok(DocumentLive {
            events,
            _task: task,
        })
    }

    async fn follow_live(&self, url: Url, sender: mpsc::Sender<DocumentLiveEvent>) {
        let mut backoff = FIRST_BACKOFF;
        let mut last_event_id: Option<String> = None;
        loop {
            match self.open_live(&url, last_event_id.as_deref()).await {
                Ok(response) => {
                    backoff = FIRST_BACKOFF;
                    if matches!(
                        relay(response, &sender, &mut last_event_id).await,
                        Ended::Finished
                    ) {
                        return;
                    }
                },
                Err(error) if !error.is_transient() => {
                    tracing::debug!(endpoint = LIVE, error = %error, "the live channel was refused; the stream ends");
                    return;
                },
                Err(error) => {
                    tracing::debug!(endpoint = LIVE, error = %error, "the live channel is unreachable; retrying");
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
        last_event_id: Option<&str>,
    ) -> Result<reqwest::Response, DriveError> {
        let http = self.inner.http.reqwest();
        let response = with_jwt(&*self.inner.credentials, |jwt| async move {
            let mut request = http
                .get(url.clone())
                .bearer_auth(jwt.expose())
                .header(ACCEPT, "text/event-stream")
                .header(headers::CLIENT_KIND, HostKind::Harness.as_str());
            if let Some(id) = last_event_id {
                request = request.header(LAST_EVENT_ID, id);
            }
            let response = request.send().await.map_err(transport)?;
            if response.status().as_u16() == 401 {
                // Why: discard-ok: a refusal whose body does not arrive is still a refusal.
                let body = response.bytes().await.unwrap_or_default();
                return Err(refusal(LIVE, &body));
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
        Err(classify(LIVE, status, &headers, &body))
    }
}

async fn relay(
    mut response: reqwest::Response,
    sender: &mpsc::Sender<DocumentLiveEvent>,
    last_event_id: &mut Option<String>,
) -> Ended {
    let mut parser = FrameParser::default();
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => return Ended::Dropped,
            Err(error) => {
                tracing::debug!(endpoint = LIVE, error = %error.without_url(), "the live channel dropped");
                return Ended::Dropped;
            },
        };
        let Some(frames) = parser.push(&chunk) else {
            tracing::debug!(
                endpoint = LIVE,
                "a live frame passed its size limit; reopening"
            );
            return Ended::Dropped;
        };
        for Frame { event, data, id } in frames {
            if id.is_some() {
                *last_event_id = id;
            }
            if event == DocumentLiveClosedEvent::NAME {
                return Ended::Finished;
            }
            let decoded = DocumentLiveEvent::decode(&event, &data);
            if matches!(decoded, DocumentLiveEvent::Other) {
                continue;
            }
            if sender.send(decoded).await.is_err() {
                return Ended::Finished;
            }
        }
    }
}

fn transport(error: reqwest::Error) -> ClientError {
    ClientError::Unreachable {
        endpoint: LIVE,
        cause: TransportFailure::Request(error.without_url()),
    }
}
