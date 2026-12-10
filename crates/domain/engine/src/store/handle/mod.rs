//! The store handle: the working copy behind one mutex, and the change feed.
//! A write runs whole under the lock, checks what it needs before it changes
//! anything, and its changes are published once the lock is released.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod artifacts;
mod fork;
mod index;
mod messages;
mod parts;
mod projects;
mod restore;
mod sessions;

pub use artifacts::ArtifactEdit;
pub use restore::Recorded;

use std::fmt;
use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::broadcast;

use crate::store::change::Change;
use crate::store::error::Result;
use crate::store::id::IdClock;
use crate::store::state::State;

const CHANGE_CAPACITY: usize = 1024;

/// A cheaply cloneable handle on the session model.
///
/// Every method is synchronous and finishes quickly; call it from
/// `spawn_blocking` on an async runtime. Writes are serialised on one lock;
/// the three decide-and-write calls run their decision under it too.
///
/// [`Store::subscribe`] yields every change written after the call. A
/// receiver that falls more than the channel capacity behind gets
/// `RecvError::Lagged` and should reload what it shows.
#[derive(Clone)]
pub struct Store {
    inner: Arc<Inner>,
}

struct Inner {
    state: Mutex<State>,
    changes: broadcast::Sender<Change>,
    ids: IdClock,
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store").finish_non_exhaustive()
    }
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}

impl Store {
    #[must_use]
    pub fn new() -> Self {
        let (changes, _) = broadcast::channel(CHANGE_CAPACITY);
        Self {
            inner: Arc::new(Inner {
                state: Mutex::new(State::default()),
                changes,
                ids: IdClock::new(),
            }),
        }
    }

    pub fn ids(&self) -> &IdClock {
        &self.inner.ids
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Change> {
        self.inner.changes.subscribe()
    }

    pub(crate) fn read<T>(&self, run: impl FnOnce(&State) -> Result<T>) -> Result<T> {
        let state = self.inner.state.lock();
        run(&state)
    }

    pub(crate) fn quiet<T>(&self, run: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.inner.state.lock();
        run(&mut state)
    }

    pub(crate) fn write<T>(
        &self,
        run: impl FnOnce(&mut State, &mut Vec<Change>) -> Result<T>,
    ) -> Result<T> {
        let mut changes = Vec::new();
        let mut state = self.inner.state.lock();
        let value = run(&mut state, &mut changes)?;
        drop(state);
        for change in changes {
            if self.inner.changes.send(change).is_err() {
                tracing::trace!("change written with no subscriber");
            }
        }
        Ok(value)
    }
}
