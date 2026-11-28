//! [`SessionEventNotifier`]: one process-wide fan-out of new session events.
//!
//! Every append commits with a `pg_notify` on [`SESSION_EVENTS_CHANNEL`]
//! carrying the context id; the notifier relays each id to in-memory
//! subscribers, so an open session stream wakes on commit. A notification
//! can be lost, so a stream also re-reads on [`crate::notify::BACKSTOP`]: the
//! notification makes delivery prompt, never correct.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_database::{HubEvent, HubSubscription, NotificationHub};
use systemprompt_identifiers::ContextId;
use systemprompt_traits::BackgroundTasks;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

pub const SESSION_EVENTS_CHANNEL: &str = "session_events";
const CAPACITY: usize = 1024;

#[derive(Debug, Clone)]
pub struct SessionEventNotifier {
    sender: broadcast::Sender<ContextId>,
}

impl SessionEventNotifier {
    #[must_use]
    pub fn spawn(tasks: &BackgroundTasks, hub: &NotificationHub) -> Self {
        let (sender, _) = broadcast::channel(CAPACITY);
        let notifier = Self { sender };
        let relay = notifier.clone();
        let subscription = hub.subscribe(&[SESSION_EVENTS_CHANNEL]);
        tasks.spawn_cancellable("session_event_listener", move |cancel| {
            relay.relay(subscription, cancel)
        });
        notifier
    }

    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<ContextId> {
        self.sender.subscribe()
    }

    async fn relay(self, mut subscription: HubSubscription, cancel: CancellationToken) {
        loop {
            let event = tokio::select! {
                () = cancel.cancelled() => return,
                event = subscription.recv() => event,
            };
            let HubEvent::Notification(notification) = event else {
                continue;
            };
            match ContextId::try_new(notification.payload.as_ref()) {
                Ok(id) => {
                    if self.sender.send(id).is_err() {
                        tracing::trace!("no open session stream for this notification");
                    }
                },
                Err(error) => {
                    tracing::debug!(%error, "ignoring malformed session event notification");
                },
            }
        }
    }
}
