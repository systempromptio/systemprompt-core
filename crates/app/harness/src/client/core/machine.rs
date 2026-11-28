//! [`StateCell`]: a machine's current state and its change channel, and the
//! [`Phase`] every machine reports.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use tokio::sync::watch;

use crate::client::core::fault::Fault;

/// The domain phase of a machine or of one of its parts.
///
/// `Content` and `Stale` both mean the state holds data; `Stale` says the
/// data is known to be old (the last refresh failed) and since when it was
/// last current. `Waiting` means an action the user took is in flight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase<E = Fault> {
    Loading,
    Empty,
    Content,
    Stale { since: DateTime<Utc> },
    Waiting,
    Error(E),
}

impl<E> Phase<E> {
    /// The phase after a refresh that found `has_content`.
    #[must_use]
    pub const fn loaded(has_content: bool) -> Self {
        if has_content {
            Self::Content
        } else {
            Self::Empty
        }
    }

    /// The phase after a refresh failed with `error`: stale when data from
    /// a refresh at `last_current` is still shown, an error otherwise.
    #[must_use]
    pub fn failed(error: E, last_current: Option<DateTime<Utc>>) -> Self {
        match last_current {
            Some(since) => Self::Stale { since },
            None => Self::Error(error),
        }
    }
}

/// A machine's state, readable at any time, watched for changes, and
/// reported to change callbacks. A change that leaves the state equal is
/// not reported.
///
/// A change callback runs synchronously on the task that made the change,
/// once per change and in order, so a listener sees every state the
/// machine reported. It must not act on the machine from inside the
/// callback; a binding hands the state to its UI thread and returns.
pub struct StateCell<S> {
    sender: Arc<watch::Sender<S>>,
    listeners: Arc<Listeners<S>>,
}

type Listener<S> = Arc<dyn Fn(&S) + Send + Sync>;

struct Listeners<S> {
    next: Mutex<u64>,
    all: Mutex<Vec<(u64, Listener<S>)>>,
}

impl<S> fmt::Debug for StateCell<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StateCell")
            .field("listeners", &self.listeners.all.lock().len())
            .finish_non_exhaustive()
    }
}

impl<S> Clone for StateCell<S> {
    fn clone(&self) -> Self {
        Self {
            sender: Arc::clone(&self.sender),
            listeners: Arc::clone(&self.listeners),
        }
    }
}

impl<S: Clone + PartialEq + Send + Sync + 'static> StateCell<S> {
    #[must_use]
    pub fn new(initial: S) -> Self {
        let (sender, _receiver) = watch::channel(initial);
        Self {
            sender: Arc::new(sender),
            listeners: Arc::new(Listeners {
                next: Mutex::new(0),
                all: Mutex::new(Vec::new()),
            }),
        }
    }

    /// The current state.
    #[must_use]
    pub fn get(&self) -> S {
        self.sender.borrow().clone()
    }

    /// A receiver that sees the latest state after each change.
    #[must_use]
    pub fn watch(&self) -> watch::Receiver<S> {
        self.sender.subscribe()
    }

    /// Registers a change callback: `listener` is called with the current
    /// state now and with every reported state after, until the returned
    /// [`Subscription`] is dropped.
    pub fn on_change(&self, listener: impl Fn(&S) + Send + Sync + 'static) -> Subscription {
        let listener: Listener<S> = Arc::new(listener);
        let id = {
            let mut next = self.listeners.next.lock();
            *next += 1;
            *next
        };
        let current = self.get();
        self.listeners.all.lock().push((id, Arc::clone(&listener)));
        listener(&current);
        let listeners = Arc::downgrade(&self.listeners);
        Subscription {
            cancel: Box::new(move || {
                if let Some(listeners) = listeners.upgrade() {
                    listeners.all.lock().retain(|(held, _)| *held != id);
                }
            }),
        }
    }

    /// Applies `change` and reports it when it changed anything.
    pub fn update(&self, change: impl FnOnce(&mut S)) {
        let changed = self.sender.send_if_modified(|state| {
            let before = state.clone();
            change(state);
            *state != before
        });
        if changed {
            let state = self.get();
            let listeners: Vec<Listener<S>> = self
                .listeners
                .all
                .lock()
                .iter()
                .map(|(_, listener)| Arc::clone(listener))
                .collect();
            for listener in listeners {
                listener(&state);
            }
        }
    }

    /// Replaces the state.
    pub fn set(&self, state: S) {
        self.update(|current| *current = state);
    }
}

/// A registered change callback; dropping it unregisters the callback.
pub struct Subscription {
    cancel: Box<dyn FnOnce() + Send + Sync>,
}

impl fmt::Debug for Subscription {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Subscription").finish_non_exhaustive()
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let cancel = std::mem::replace(&mut self.cancel, Box::new(|| {}));
        cancel();
    }
}
