//! [`ControlConsumer`]: hands each queued control command over once and
//! acknowledges it after it is applied.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use systemprompt_models::sessions::ControlEnvelope;
use systemprompt_traits::CancellationToken;
use tokio::sync::watch;

use super::cursor::{ControlCursor, ControlCursorError};
use super::source::{ControlLinkError, ControlSource, Renewal};
use crate::protocol::DeviceCredential;

const POLL: Duration = Duration::from_secs(2);
const FIRST_RETRY: Duration = Duration::from_secs(1);
const SLOWEST_RETRY: Duration = Duration::from_mins(1);

/// Whether the last read of the queue reached the instance; `Refused` once
/// the instance refused the read and no renewed device credential replaced
/// the refused one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlLink {
    Online,
    Offline,
    Refused,
}

pub struct ControlConsumer {
    source: Arc<dyn ControlSource>,
    cursor: ControlCursor,
    applied: Option<u64>,
    handed: Option<u64>,
    acknowledged: Option<u64>,
    buffer: VecDeque<ControlEnvelope>,
    retry: Duration,
    poll: Duration,
    link: watch::Sender<ControlLink>,
    renewed: bool,
}

impl std::fmt::Debug for ControlConsumer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ControlConsumer")
            .field("applied", &self.applied)
            .field("handed", &self.handed)
            .field("link", &*self.link.borrow())
            .finish_non_exhaustive()
    }
}

impl ControlConsumer {
    pub async fn open(
        source: Arc<dyn ControlSource>,
        cursor: ControlCursor,
    ) -> Result<Self, ControlCursorError> {
        let applied = cursor.load().await?;
        Ok(Self {
            source,
            cursor,
            applied,
            handed: applied,
            acknowledged: None,
            buffer: VecDeque::new(),
            retry: FIRST_RETRY,
            poll: POLL,
            link: watch::Sender::new(ControlLink::Online),
            renewed: false,
        })
    }

    #[must_use]
    pub const fn polling_every(mut self, poll: Duration) -> Self {
        self.poll = poll;
        self
    }

    #[must_use]
    pub fn link(&self) -> watch::Receiver<ControlLink> {
        self.link.subscribe()
    }

    #[must_use]
    pub const fn applied_through(&self) -> Option<u64> {
        self.applied
    }

    pub async fn next(&mut self, cancel: &CancellationToken) -> Option<ControlEnvelope> {
        loop {
            if let Some(command) = self.buffer.pop_front() {
                self.handed = Some(command.seq);
                return Some(command);
            }
            let wait = self.fill().await;
            if !self.buffer.is_empty() {
                continue;
            }
            tokio::select! {
                () = cancel.cancelled() => return None,
                () = tokio::time::sleep(wait) => {},
            }
        }
    }

    pub async fn applied(&mut self, seq: u64) -> Result<(), ControlCursorError> {
        if self.applied.is_some_and(|applied| applied >= seq) {
            return Ok(());
        }
        self.cursor.store(seq).await?;
        self.applied = Some(seq);
        self.acknowledge().await;
        Ok(())
    }

    async fn fill(&mut self) -> Duration {
        self.acknowledge().await;
        let after = self.handed;
        match self.source.read(after).await {
            Ok(batch) => {
                self.retry = FIRST_RETRY;
                self.renewed = false;
                self.link.send_replace(ControlLink::Online);
                self.buffer.extend(
                    batch
                        .commands
                        .into_iter()
                        .filter(|command| after.is_none_or(|after| command.seq > after)),
                );
                self.poll
            },
            Err(ControlLinkError::Unreachable(error)) => {
                tracing::debug!(%error, "control queue unreachable; backing off");
                self.link.send_replace(ControlLink::Offline);
                let wait = self.retry;
                self.retry = (self.retry * 2).min(SLOWEST_RETRY);
                wait
            },
            Err(ControlLinkError::Refused(refusal)) => {
                tracing::warn!(status = refusal.status, key = ?refusal.error_key, "control queue refused");
                self.link.send_replace(ControlLink::Refused);
                SLOWEST_RETRY
            },
            Err(ControlLinkError::DeviceRefused(refused)) => self.renew(Some(&refused)).await,
            Err(ControlLinkError::Unenrolled) => self.renew(None).await,
        }
    }

    async fn renew(&mut self, refused: Option<&DeviceCredential>) -> Duration {
        if self.renewed {
            self.renewed = false;
            tracing::warn!("the renewed device credential was refused too; control waits");
            self.link.send_replace(ControlLink::Refused);
            return SLOWEST_RETRY;
        }
        match self.source.renew(refused).await {
            Renewal::Renewed => {
                tracing::info!(
                    "the device credential was renewed; reading the control queue again"
                );
                self.renewed = true;
                Duration::ZERO
            },
            Renewal::Refused => {
                tracing::warn!("the device credential could not be renewed; control waits");
                self.link.send_replace(ControlLink::Refused);
                SLOWEST_RETRY
            },
        }
    }

    async fn acknowledge(&mut self) {
        let Some(applied) = self.applied else {
            return;
        };
        if self.acknowledged.is_some_and(|acked| acked >= applied) {
            return;
        }
        match self.source.acknowledge(applied).await {
            Ok(()) => self.acknowledged = Some(applied),
            Err(error) => {
                tracing::debug!(%error, through = applied, "control acknowledgement deferred");
            },
        }
    }
}
