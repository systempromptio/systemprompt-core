//! Following one session's stream for a machine: open it after a cursor,
//! close it in the background, resume it from the last cursor in the
//! foreground, and never pass an event at or before that cursor twice.
//!
//! A connection that drops is resumed by the stream itself; while it is,
//! the follower reports `Reconnecting` with the attempt, and the next event
//! reports `Live` again.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use futures::StreamExt;
use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::SessionCursor;
use systemprompt_traits::OwnedTask;
use tokio::sync::watch;

use crate::client::core::context::ClientContext;
use crate::client::core::fault::Fault;
use crate::client::core::lifecycle::Presence;
use crate::client::core::observed::ObservedEvent;

/// What the follower tells its machine.
#[derive(Debug, Clone, PartialEq)]
pub enum FollowUpdate {
    Connecting {
        after: Option<SessionCursor>,
    },
    Reconnecting {
        after: Option<SessionCursor>,
        attempt: u32,
    },
    Event(ObservedEvent),
    Paused,
    Ended(StreamEnd),
}

/// Why a followed stream stopped for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEnd {
    Finished,
    Failed(Fault),
}

/// Where a machine's followed stream is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamPhase {
    Idle,
    Connecting,
    Reconnecting { attempt: u32 },
    Live,
    Paused,
    Ended(StreamEnd),
}

impl StreamPhase {
    #[must_use]
    pub fn after(update: &FollowUpdate) -> Self {
        match update {
            FollowUpdate::Connecting { .. } => Self::Connecting,
            FollowUpdate::Reconnecting { attempt, .. } => Self::Reconnecting { attempt: *attempt },
            FollowUpdate::Event(_) => Self::Live,
            FollowUpdate::Paused => Self::Paused,
            FollowUpdate::Ended(end) => Self::Ended(end.clone()),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Follower {
    _task: OwnedTask<()>,
}

pub(crate) fn follow(
    context: ClientContext,
    context_id: ContextId,
    after: Option<SessionCursor>,
    mut sink: impl FnMut(FollowUpdate) + Send + 'static,
) -> Follower {
    let task = OwnedTask::spawn("client-follow", async move {
        let mut cursor = after;
        let mut presence = context.lifecycle().watch();
        let mut revocation = context.revocation();
        loop {
            if !foreground(&mut presence, &mut revocation, &mut sink).await {
                return;
            }
            let mut stream = match context.phone().session_stream_with(
                &context_id,
                cursor,
                context.stream_policy(),
            ) {
                Ok(stream) => stream,
                Err(error) => {
                    sink(FollowUpdate::Ended(StreamEnd::Failed(
                        context.fault(&error),
                    )));
                    return;
                },
            };
            sink(FollowUpdate::Connecting { after: cursor });
            let mut reconnects = stream.reconnects();
            let mut watching = true;
            loop {
                tokio::select! {
                    changed = reconnects.changed(), if watching => {
                        if changed.is_err() {
                            watching = false;
                            continue;
                        }
                        let attempt = *reconnects.borrow_and_update();
                        if attempt > 0 {
                            sink(FollowUpdate::Reconnecting { after: cursor, attempt });
                        }
                    },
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
                    _ = revocation.changed() => {
                        sink(FollowUpdate::Ended(StreamEnd::Failed(Fault::CredentialRefused)));
                        return;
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
    Follower { _task: task }
}

async fn foreground(
    presence: &mut watch::Receiver<Presence>,
    revocation: &mut watch::Receiver<bool>,
    sink: &mut impl FnMut(FollowUpdate),
) -> bool {
    if *revocation.borrow_and_update() {
        sink(FollowUpdate::Ended(StreamEnd::Failed(
            Fault::CredentialRefused,
        )));
        return false;
    }
    if *presence.borrow_and_update() == Presence::Background {
        sink(FollowUpdate::Paused);
    }
    while *presence.borrow_and_update() == Presence::Background {
        tokio::select! {
            changed = presence.changed() => if changed.is_err() {
                return false;
            },
            _ = revocation.changed() => {
                sink(FollowUpdate::Ended(StreamEnd::Failed(Fault::CredentialRefused)));
                return false;
            },
        }
    }
    true
}
