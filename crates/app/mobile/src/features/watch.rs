//! [`FeatureWatch`]: one registered change callback of any exported machine:
//! sign-in, the session, home and every feature surface.
//!
//! A callback is registered on the library's runtime and every action runs
//! there, so the first call (with the current state) and every later one
//! arrive on a runtime worker thread, never on the thread that registered
//! it, and in the order the machine reported them.
//!
//! A machine that changes once per streamed token (a chat reply) is watched
//! with `watch_coalesced`: the first state is delivered at once, and every
//! later burst is delivered as its latest state at most once per interval
//! ([`COALESCE`], about 30 a second), so a reply does not rebuild and cross
//! the whole snapshot for every token. The last state of a burst is always
//! delivered while the watch is held: a flush that wakes after the watch was
//! released finds its pending state gone and delivers nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "chat")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use systemprompt_harness::client::core::{StateCell, Subscription};

use crate::error::MobileError;
use crate::runtime;

/// Keeps one change callback registered: the callback stops when this is
/// released or [`FeatureWatch::cancel`] is called.
#[derive(Debug, uniffi::Object)]
pub struct FeatureWatch {
    subscription: Mutex<Option<Subscription>>,
}

impl FeatureWatch {
    pub(crate) fn hold(subscription: Subscription) -> Arc<Self> {
        Arc::new(Self {
            subscription: Mutex::new(Some(subscription)),
        })
    }
}

#[uniffi::export]
impl FeatureWatch {
    pub fn cancel(&self) {
        drop(
            self.subscription
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
    }
}

pub const COALESCE: Duration = Duration::from_millis(33);

/// The latest undelivered state of a coalesced watch.
#[derive(Debug)]
pub struct Coalescer<S> {
    pending: Mutex<Option<S>>,
}

impl<S> Default for Coalescer<S> {
    fn default() -> Self {
        Self {
            pending: Mutex::new(None),
        }
    }
}

impl<S> Coalescer<S> {
    pub fn offer(&self, state: S) -> bool {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let schedule = pending.is_none();
        *pending = Some(state);
        schedule
    }

    pub fn take(&self) -> Option<S> {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

#[cfg(feature = "chat")]
pub(crate) async fn watch_coalesced<S, T>(
    cell: StateCell<S>,
    snapshot: impl Fn(&S) -> T + Send + Sync + 'static,
    deliver: impl Fn(T) + Send + Sync + 'static,
    interval: Duration,
) -> Result<Arc<FeatureWatch>, MobileError>
where
    S: Clone + PartialEq + Send + Sync + 'static,
    T: 'static,
{
    runtime::run(async move {
        let handle = tokio::runtime::Handle::current();
        let pending = Arc::new(Coalescer::<S>::default());
        let render: Arc<dyn Fn(&S) + Send + Sync> =
            Arc::new(move |state: &S| deliver(snapshot(state)));
        let first = AtomicBool::new(true);
        let subscription = cell.on_change(move |state| {
            if first.swap(false, Ordering::AcqRel) {
                render(state);
                return;
            }
            if !pending.offer(state.clone()) {
                return;
            }
            let pending = Arc::downgrade(&pending);
            let render = Arc::clone(&render);
            // Why: discard-ok: a flush renders nothing once the watch is gone.
            drop(handle.spawn(async move {
                tokio::time::sleep(interval).await;
                if let Some(latest) = pending.upgrade().and_then(|held| held.take()) {
                    render(&latest);
                }
            }));
        });
        Ok(FeatureWatch::hold(subscription))
    })
    .await
}

pub(crate) async fn watch<S, T>(
    cell: StateCell<S>,
    snapshot: impl Fn(&S) -> T + Send + Sync + 'static,
    deliver: impl Fn(T) + Send + Sync + 'static,
) -> Result<Arc<FeatureWatch>, MobileError>
where
    S: Clone + PartialEq + Send + Sync + 'static,
    T: 'static,
{
    runtime::run(async move {
        let subscription = cell.on_change(move |state| deliver(snapshot(state)));
        Ok(FeatureWatch::hold(subscription))
    })
    .await
}
