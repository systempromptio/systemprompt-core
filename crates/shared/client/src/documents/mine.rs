//! [`PersonDocumentStream`]: the caller's own AG-UI stream
//! (`GET /api/v1/stream/agui`) narrowed to their document events, read as
//! [`DocumentLiveEvent`]s.
//!
//! A share, an access request and an ownership transfer reach the people they
//! concern on this stream, not on a document's live channel. Each frame is
//! read with [`DocumentLiveEvent::from_personal_frame`]: a `document.*`
//! event the decoder knows is handed on, every other event is skipped. A
//! host that already reads this stream for other events calls that function
//! on each frame's data instead of opening a second stream.
//!
//! The stream carries no event ids, so a channel that drops, or cannot be
//! reached for a transient reason, is opened again from the live point after
//! a backoff that doubles from one second to thirty; the backoff starts over
//! once a channel opens. A refusal ends the stream; opening it the first
//! time answers a refusal as the error.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use futures::StreamExt;
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::client::DocumentLiveEvent;
use url::Url;

use super::live::{FIRST_BACKOFF, MAX_BACKOFF, SseEvents, connect};
use crate::phone::{PhoneClient, PhoneResult};

/// The caller's document events; `next` answers `None` once the stream
/// has ended.
pub struct PersonDocumentStream {
    client: PhoneClient,
    url: Url,
    events: Option<SseEvents>,
    backoff: Duration,
    finished: bool,
}

impl std::fmt::Debug for PersonDocumentStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PersonDocumentStream")
            .field("finished", &self.finished)
            .finish_non_exhaustive()
    }
}

impl PhoneClient {
    pub async fn follow_my_documents(&self) -> PhoneResult<PersonDocumentStream> {
        let url = self.url(ApiPaths::STREAM_AGUI, &[])?;
        let events = match connect(self, &url, None).await {
            Ok(events) => Some(events),
            Err(error) if error.is_transient() => {
                tracing::debug!(error = %error, "the personal stream is unreachable; retrying");
                None
            },
            Err(error) => return Err(error),
        };
        Ok(PersonDocumentStream {
            client: self.clone(),
            url,
            events,
            backoff: FIRST_BACKOFF,
            finished: false,
        })
    }
}

impl PersonDocumentStream {
    pub async fn next(&mut self) -> Option<DocumentLiveEvent> {
        while !self.finished {
            let Some(events) = self.events.as_mut() else {
                self.reopen().await;
                continue;
            };
            match events.next().await {
                Some(Ok(sse)) => {
                    let data = sse.data.unwrap_or_default();
                    if let Some(event) = DocumentLiveEvent::from_personal_frame(&data) {
                        return Some(event);
                    }
                },
                Some(Err(error)) => {
                    tracing::debug!(error = %error, "the personal stream dropped");
                    self.events = None;
                },
                None => self.events = None,
            }
        }
        None
    }

    async fn reopen(&mut self) {
        tokio::time::sleep(self.backoff).await;
        match connect(&self.client, &self.url, None).await {
            Ok(events) => {
                self.backoff = FIRST_BACKOFF;
                self.events = Some(events);
            },
            Err(error) if error.is_transient() => {
                tracing::debug!(error = %error, "the personal stream is unreachable; retrying");
                self.backoff = self.backoff.saturating_mul(2).min(MAX_BACKOFF);
            },
            Err(error) => {
                tracing::debug!(error = %error, "the personal stream was refused; it ends");
                self.finished = true;
            },
        }
    }
}
