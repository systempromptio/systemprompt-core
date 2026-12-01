//! [`Publisher`]: uploads a session's journal to the instance in order.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::sessions::{PublishBatch, SessionCursor, TurnIndex};
use systemprompt_traits::CancellationToken;
use tokio::sync::{Mutex, Notify, watch};

use super::error::PublishError;
use super::ingest::{DynIngest, IngestError, PublishRefusal};
use super::journal::Journal;
use super::state::PublishState;

pub const PUBLISH_BATCH: usize = 200;
const FIRST_RETRY: Duration = Duration::from_secs(1);
const SLOWEST_RETRY: Duration = Duration::from_mins(1);

pub struct Publisher {
    journal: Mutex<Journal>,
    ingest: DynIngest,
    wake: Notify,
    state: watch::Sender<PublishState>,
}

impl std::fmt::Debug for Publisher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Publisher")
            .field("state", &*self.state.borrow())
            .finish_non_exhaustive()
    }
}

impl Publisher {
    #[must_use]
    pub fn new(journal: Journal, ingest: DynIngest) -> Self {
        let initial = PublishState::Synced.with_unacknowledged(journal.pending().len());
        Self {
            journal: Mutex::new(journal),
            ingest,
            wake: Notify::new(),
            state: watch::Sender::new(initial),
        }
    }

    #[must_use]
    pub fn state(&self) -> watch::Receiver<PublishState> {
        self.state.subscribe()
    }

    pub async fn record(
        &self,
        turn: TurnIndex,
        event: AgUiEvent,
    ) -> Result<SessionCursor, PublishError> {
        let mut journal = self.journal.lock().await;
        let seq = journal.append(turn, event).await?;
        let count = journal.pending().len();
        drop(journal);
        self.state
            .send_modify(|state| *state = state.with_unacknowledged(count));
        self.wake.notify_one();
        Ok(seq)
    }

    pub async fn flush(&self) -> Result<PublishState, PublishError> {
        loop {
            let journal = self.journal.lock().await;
            let events: Vec<_> = journal
                .pending()
                .iter()
                .take(PUBLISH_BATCH)
                .cloned()
                .collect();
            let context_id = journal.context_id().clone();
            drop(journal);
            if events.is_empty() {
                return Ok(self.settle(PublishState::Synced));
            }
            let answer = self
                .ingest
                .publish(&context_id, &PublishBatch { events })
                .await;
            let mut journal = self.journal.lock().await;
            let ack = match answer {
                Ok(ack) => ack,
                Err(IngestError::Unreachable { source }) => {
                    tracing::debug!(
                        context_id = %context_id,
                        error = %source,
                        "session upload deferred: instance unreachable"
                    );
                    let unacknowledged = journal.pending().len();
                    return Ok(self.settle(PublishState::Offline { unacknowledged }));
                },
                Err(IngestError::Refused(reason)) => {
                    let unacknowledged = journal.pending().len();
                    return Ok(self.settle(PublishState::Refused {
                        unacknowledged,
                        reason,
                    }));
                },
            };
            if !journal.acknowledge(ack).await? {
                let unacknowledged = journal.pending().len();
                return Ok(self.settle(PublishState::Refused {
                    unacknowledged,
                    reason: PublishRefusal::Stalled,
                }));
            }
            let unacknowledged = journal.pending().len();
            drop(journal);
            self.settle(PublishState::Synced.with_unacknowledged(unacknowledged));
        }
    }

    pub async fn run(&self, cancel: CancellationToken) {
        let mut retry = FIRST_RETRY;
        loop {
            let wait = match self.flush().await {
                Ok(PublishState::Synced | PublishState::Pending { .. }) => {
                    retry = FIRST_RETRY;
                    None
                },
                Ok(PublishState::Offline { .. }) => Some(next_retry(&mut retry)),
                Ok(PublishState::Refused { .. }) => Some(SLOWEST_RETRY),
                Err(error) => {
                    tracing::warn!(%error, "the session publish journal failed; retrying");
                    Some(next_retry(&mut retry))
                },
            };
            match wait {
                None => tokio::select! {
                    () = cancel.cancelled() => return,
                    () = self.wake.notified() => {},
                },
                Some(delay) => tokio::select! {
                    () = cancel.cancelled() => return,
                    () = tokio::time::sleep(delay) => {},
                },
            }
        }
    }

    fn settle(&self, state: PublishState) -> PublishState {
        self.state.send_replace(state);
        state
    }
}

fn next_retry(retry: &mut Duration) -> Duration {
    let delay = *retry;
    *retry = (*retry * 2).min(SLOWEST_RETRY);
    delay
}
