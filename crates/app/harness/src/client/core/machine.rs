//! [`StateCell`]: a machine's current state and its change channel, and the
//! [`Phase`] every machine reports.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use parking_lot::{Mutex, ReentrantMutex};
use tokio::sync::watch;

use crate::client::core::fault::Fault;

/// The domain phase of a machine or of one of its parts: the plain
/// `systemprompt_models::session::phase::Phase`, whose fault is a [`Fault`]
/// unless a machine names its own.
pub type Phase<E = Fault> = systemprompt_models::session::phase::Phase<E>;

/// A machine's state, readable at any time, watched for changes, and
/// reported to change callbacks. A change that leaves the state equal is
/// not reported.
///
/// The state is held behind an `Arc`: a change copies it once to compare
/// the result with what it replaces, and every listener of that change is
/// handed the one shared result, so a change costs one copy however many
/// listeners there are, and a listener that keeps a state keeps it by
/// [`StateCell::on_change_shared`] without copying it again.
///
/// A change callback runs synchronously on the task that made the change,
/// once per change and in order, so a listener sees every state the
/// machine reported: registering delivers the current state and every
/// update delivers its state under one delivery lock, so no newer state
/// overtakes an older one. The lock is re-entrant: a callback that reads or
/// updates the same cell on its own thread does not deadlock. It must not act
/// on the machine from inside the callback; a binding hands the state to its UI
/// thread and returns.
pub struct StateCell<S> {
    sender: Arc<watch::Sender<Arc<S>>>,
    listeners: Arc<Listeners<S>>,
}

type Listener<S> = Arc<dyn Fn(&Arc<S>) + Send + Sync>;

struct Listeners<S> {
    next: Mutex<u64>,
    all: Mutex<Vec<(u64, Listener<S>)>>,
    delivery: ReentrantMutex<()>,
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
        let (sender, _receiver) = watch::channel(Arc::new(initial));
        Self {
            sender: Arc::new(sender),
            listeners: Arc::new(Listeners {
                next: Mutex::new(0),
                all: Mutex::new(Vec::new()),
                delivery: ReentrantMutex::new(()),
            }),
        }
    }

    #[must_use]
    pub fn get(&self) -> S {
        S::clone(&self.sender.borrow())
    }

    #[must_use]
    pub fn shared(&self) -> Arc<S> {
        Arc::clone(&self.sender.borrow())
    }

    #[must_use]
    pub fn watch(&self) -> watch::Receiver<Arc<S>> {
        self.sender.subscribe()
    }

    pub fn on_change(&self, listener: impl Fn(&S) + Send + Sync + 'static) -> Subscription {
        self.on_change_shared(move |state: &Arc<S>| listener(state.as_ref()))
    }

    pub fn on_change_shared(
        &self,
        listener: impl Fn(&Arc<S>) + Send + Sync + 'static,
    ) -> Subscription {
        let listener: Listener<S> = Arc::new(listener);
        let id = {
            let mut next = self.listeners.next.lock();
            *next += 1;
            *next
        };
        let delivering = self.listeners.delivery.lock();
        let current = self.shared();
        listener(&current);
        self.listeners.all.lock().push((id, Arc::clone(&listener)));
        drop(delivering);
        let listeners = Arc::downgrade(&self.listeners);
        Subscription {
            cancel: Box::new(move || {
                if let Some(listeners) = listeners.upgrade() {
                    listeners.all.lock().retain(|(held, _)| *held != id);
                }
            }),
        }
    }

    pub fn update(&self, change: impl FnOnce(&mut S)) {
        let _delivering = self.listeners.delivery.lock();
        let changed = self.sender.send_if_modified(|current| {
            let mut next = S::clone(current);
            change(&mut next);
            if next == **current {
                return false;
            }
            *current = Arc::new(next);
            true
        });
        if changed {
            let state = self.shared();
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
