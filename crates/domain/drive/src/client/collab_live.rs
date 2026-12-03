//! [`CollabLive`]: a document's live channel
//! (`GET /api/v1/documents/{id}/live`) read as the events a live replica
//! acts on: the ready mark, collab updates, awareness, resync requests and
//! the end of access.
//!
//! The channel reopens after a drop with a backoff that doubles from one
//! second to thirty, resuming from the last event id it saw, so an update
//! relayed while it was away arrives on the reopened channel. A refusal or
//! `document.live.closed` hands on [`CollabLiveEvent::Revoked`] and ends the
//! stream; dropping the [`CollabLive`] stops its task.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use reqwest::header::ACCEPT;
use systemprompt_device::client::{ClientError, TransportFailure, with_jwt};
use systemprompt_identifiers::{DocumentEditSessionId, DocumentId, UserId, headers};
use systemprompt_models::bridge::host::HostKind;
use systemprompt_models::documents::{
    DocumentAwarenessEvent, DocumentCollabUpdateEvent, DocumentLiveClosedEvent,
    DocumentLiveReadyEvent, DocumentLiveResyncEvent, LiveResyncReason,
};
use systemprompt_traits::OwnedTask;
use tokio::sync::mpsc;
use url::Url;

use super::DriveClient;
use super::collab_wire::decode;
use super::frames::{Frame, FrameParser};
use crate::error::{DriveError, classify};
use crate::http::refusal;

const LIVE: &str = "GET /api/v1/documents/{id}/live";
const FIRST_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const BUFFER: usize = 256;

/// The collab events of one document; `next` answers `None` once the stream has
/// ended.
#[derive(Debug)]
pub struct CollabLive {
    events: mpsc::Receiver<CollabLiveEvent>,
    _task: OwnedTask<()>,
}

impl CollabLive {
    pub async fn next(&mut self) -> Option<CollabLiveEvent> {
        self.events.recv().await
    }
}

/// One event of the live channel a replica acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollabLiveEvent {
    Ready {
        session: Option<DocumentEditSessionId>,
        seq: Option<i64>,
    },
    Update {
        session: DocumentEditSessionId,
        seq: i64,
        update: Vec<u8>,
        author: UserId,
    },
    Awareness(Box<DocumentAwarenessEvent>),
    Resync(LiveResyncReason),
    Revoked,
}

impl CollabLiveEvent {
    fn decode(event: &str, data: &str) -> Option<Self> {
        match event {
            DocumentLiveReadyEvent::NAME => {
                let ready: DocumentLiveReadyEvent = serde_json::from_str(data).ok()?;
                Some(Self::Ready {
                    session: ready.edit_session_id,
                    seq: ready.seq,
                })
            },
            DocumentCollabUpdateEvent::NAME => {
                let update: DocumentCollabUpdateEvent = serde_json::from_str(data).ok()?;
                Some(Self::Update {
                    session: update.edit_session_id,
                    seq: update.seq,
                    update: decode(&update.update_b64)?,
                    author: update.author_id,
                })
            },
            DocumentAwarenessEvent::NAME => serde_json::from_str(data)
                .ok()
                .map(|event| Self::Awareness(Box::new(event))),
            DocumentLiveResyncEvent::NAME => serde_json::from_str::<DocumentLiveResyncEvent>(data)
                .ok()
                .map(|event| Self::Resync(event.reason)),
            DocumentLiveClosedEvent::NAME => Some(Self::Revoked),
            _ => None,
        }
    }
}

enum CollabEnded {
    Finished,
    Dropped,
}

impl DriveClient {
    pub fn collab_live(&self, id: &DocumentId) -> Result<CollabLive, DriveError> {
        let url = self.document_url(id, &["live"])?;
        let (sender, events) = mpsc::channel(BUFFER);
        let client = self.clone();
        let task = OwnedTask::spawn("drive-collab-live", async move {
            client.follow_collab(url, sender).await;
        });
        Ok(CollabLive {
            events,
            _task: task,
        })
    }

    async fn follow_collab(&self, url: Url, sender: mpsc::Sender<CollabLiveEvent>) {
        let mut backoff = FIRST_BACKOFF;
        let mut last_event_id: Option<String> = None;
        loop {
            match self.open_collab(&url, last_event_id.as_deref()).await {
                Ok(response) => {
                    backoff = FIRST_BACKOFF;
                    if matches!(
                        relay(response, &sender, &mut last_event_id).await,
                        CollabEnded::Finished
                    ) {
                        return;
                    }
                },
                Err(error) if !error.is_transient() => {
                    tracing::debug!(endpoint = LIVE, error = %error, "the collab channel was refused; the stream ends");
                    if matches!(
                        error,
                        DriveError::Forbidden { .. } | DriveError::NotFound { .. }
                    ) {
                        // Why: discard-ok: a receiver already gone needs no word that access ended.
                        let _sent = sender.send(CollabLiveEvent::Revoked).await;
                    }
                    return;
                },
                Err(error) => {
                    tracing::debug!(endpoint = LIVE, error = %error, "the collab channel is unreachable; retrying");
                },
            }
            if sender.is_closed() {
                return;
            }
            tokio::time::sleep(backoff).await;
            backoff = backoff.saturating_mul(2).min(MAX_BACKOFF);
        }
    }

    async fn open_collab(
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
                request = request.header("last-event-id", id);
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
    sender: &mpsc::Sender<CollabLiveEvent>,
    last_event_id: &mut Option<String>,
) -> CollabEnded {
    let mut parser = FrameParser::default();
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => return CollabEnded::Dropped,
            Err(error) => {
                tracing::debug!(endpoint = LIVE, error = %error.without_url(), "the collab channel dropped");
                return CollabEnded::Dropped;
            },
        };
        let Some(frames) = parser.push(&chunk) else {
            tracing::debug!(
                endpoint = LIVE,
                "a collab frame passed its size limit; reopening"
            );
            return CollabEnded::Dropped;
        };
        for Frame { event, data, id } in frames {
            if id.is_some() {
                *last_event_id = id;
            }
            let Some(decoded) = CollabLiveEvent::decode(&event, &data) else {
                continue;
            };
            let revoked = decoded == CollabLiveEvent::Revoked;
            if sender.send(decoded).await.is_err() || revoked {
                return CollabEnded::Finished;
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
