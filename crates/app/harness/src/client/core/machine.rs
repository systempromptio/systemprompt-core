//! [`StateCell`]: a machine's current state and its change channel, and the
//! [`Phase`] every machine reports.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use tokio::sync::watch;
use tokio::task::AbortHandle;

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

/// A machine's state, readable at any time and watched for changes. A
/// change that leaves the state equal is not reported.
#[derive(Debug)]
pub struct StateCell<S> {
    sender: Arc<watch::Sender<S>>,
}

impl<S> Clone for StateCell<S> {
    fn clone(&self) -> Self {
        Self {
            sender: Arc::clone(&self.sender),
        }
    }
}

impl<S: Clone + PartialEq> StateCell<S> {
    #[must_use]
    pub fn new(initial: S) -> Self {
        let (sender, _receiver) = watch::channel(initial);
        Self {
            sender: Arc::new(sender),
        }
    }

    /// The current state.
    #[must_use]
    pub fn get(&self) -> S {
        self.sender.borrow().clone()
    }

    /// A receiver that sees every reported change.
    #[must_use]
    pub fn watch(&self) -> watch::Receiver<S> {
        self.sender.subscribe()
    }

    /// Applies `change` and reports it when it changed anything.
    pub fn update(&self, change: impl FnOnce(&mut S)) {
        self.sender.send_if_modified(|state| {
            let before = state.clone();
            change(state);
            *state != before
        });
    }

    /// Replaces the state.
    pub fn set(&self, state: S) {
        self.update(|current| *current = state);
    }
}

/// A running change callback; dropping it stops the callback.
#[derive(Debug)]
pub struct Subscription {
    task: AbortHandle,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Calls `listener` with the current state and then with every change, on
/// the tokio runtime, until the returned [`Subscription`] is dropped. This
/// is the change callback a binding layer hands to its native listener.
pub fn observe<S>(cell: &StateCell<S>, listener: impl Fn(S) + Send + 'static) -> Subscription
where
    S: Clone + PartialEq + Send + Sync + 'static,
{
    let mut receiver = cell.watch();
    let task = tokio::spawn(async move {
        loop {
            let state = receiver.borrow_and_update().clone();
            listener(state);
            if receiver.changed().await.is_err() {
                break;
            }
        }
    });
    Subscription {
        task: task.abort_handle(),
    }
}
