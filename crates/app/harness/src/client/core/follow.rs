//! Following one session's stream for a machine: open it after a cursor,
//! close it in the background, resume it from the last cursor in the
//! foreground, and never pass an event at or before that cursor twice.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use futures::StreamExt;
use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::SessionCursor;
use tokio::task::AbortHandle;

use crate::client::core::context::ClientContext;
use crate::client::core::fault::Fault;
use crate::client::core::lifecycle::Presence;
use crate::client::core::observed::ObservedEvent;

/// What the follower tells its machine.
#[derive(Debug, Clone, PartialEq)]
pub enum FollowUpdate {
    /// A connection is being opened, from the start or after a cursor.
    Connecting { after: Option<SessionCursor> },
    Event(ObservedEvent),
    /// The app went to the background and the connection was closed.
    Paused,
    Ended(StreamEnd),
}

/// Why a followed stream stopped for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEnd {
    /// The session reached its terminal event.
    Finished,
    Failed(Fault),
}

/// Where a machine's followed stream is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamPhase {
    /// Not opened yet.
    Idle,
    Connecting,
    /// At least one event arrived on the current connection.
    Live,
    /// Closed because the app is in the background; resumes from the
    /// cursor in the foreground.
    Paused,
    Ended(StreamEnd),
}

impl StreamPhase {
    /// The phase after `update`.
    #[must_use]
    pub fn after(update: &FollowUpdate) -> Self {
        match update {
            FollowUpdate::Connecting { .. } => Self::Connecting,
            FollowUpdate::Event(_) => Self::Live,
            FollowUpdate::Paused => Self::Paused,
            FollowUpdate::Ended(end) => Self::Ended(end.clone()),
        }
    }
}

/// A running follower; dropping it closes the stream.
#[derive(Debug)]
pub(crate) struct Follower {
    task: AbortHandle,
}

impl Drop for Follower {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub(crate) fn follow(
    context: ClientContext,
    context_id: ContextId,
    after: Option<SessionCursor>,
    mut sink: impl FnMut(FollowUpdate) + Send + 'static,
) -> Follower {
    let task = tokio::spawn(async move {
        let mut cursor = after;
        let mut presence = context.lifecycle().watch();
        loop {
            while *presence.borrow_and_update() == Presence::Background {
                if presence.changed().await.is_err() {
                    return;
                }
            }
            let mut stream = match context.phone().session_stream_with(
                &context_id,
                cursor,
                context.stream_policy(),
            ) {
                Ok(stream) => stream,
                Err(error) => {
                    sink(FollowUpdate::Ended(StreamEnd::Failed(context.fault(&error))));
                    return;
                },
            };
            sink(FollowUpdate::Connecting { after: cursor });
            loop {
                tokio::select! {
                    item = stream.next() => match item {
                        Some(Ok(event)) => {
                            if cursor.is_some_and(|last| event.seq <= last) {
                                continue;
                            }
                            cursor = Some(event.seq);
                            sink(FollowUpdate::Event(event.into()));
                        },
                        Some(Err(error)) => {
                            sink(FollowUpdate::Ended(StreamEnd::Failed(context.fault(&error))));
                            return;
                        },
                        None => {
                            sink(FollowUpdate::Ended(StreamEnd::Finished));
                            return;
                        },
                    },
                    changed = presence.changed() => {
                        if changed.is_err() {
                            return;
                        }
                        if *presence.borrow_and_update() == Presence::Background {
                            sink(FollowUpdate::Paused);
                            break;
                        }
                    },
                }
            }
        }
    });
    Follower {
        task: task.abort_handle(),
    }
}
