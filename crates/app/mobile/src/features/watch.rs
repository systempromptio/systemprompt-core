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
//! the whole snapshot for every token. A pending state is the machine's
//! shared state, held without copying it. One flusher task per watch delivers
//! the bursts one at a time and reads the newest pending state when it
//! sends, so an older state never reaches the callback after a newer one and
//! the last state of a burst is always delivered while the watch is held.
//! Releasing the watch stops its flusher.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "chat")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use systemprompt_harness::client::core::{StateCell, Subscription};
use systemprompt_traits::OwnedTask;
use tokio::sync::Notify;

use crate::error::MobileError;
use crate::runtime;

/// Keeps one change callback registered: the callback stops when this is
/// released or [`FeatureWatch::cancel`] is called.
#[derive(Debug, uniffi::Object)]
pub struct FeatureWatch {
    subscription: Mutex<Option<Subscription>>,
    flusher: Mutex<Option<OwnedTask<()>>>,
}

impl FeatureWatch {
    pub(crate) fn hold(subscription: Subscription) -> Arc<Self> {
        Arc::new(Self {
            subscription: Mutex::new(Some(subscription)),
            flusher: Mutex::new(None),
        })
    }

    #[cfg(feature = "chat")]
    fn hold_flushed(subscription: Subscription, flusher: OwnedTask<()>) -> Arc<Self> {
        Arc::new(Self {
            subscription: Mutex::new(Some(subscription)),
            flusher: Mutex::new(Some(flusher)),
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
        drop(
            self.flusher
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
    }
}

pub const COALESCE: Duration = Duration::from_millis(33);

/// The latest undelivered state of a coalesced watch, and the wake of the
/// one flusher that delivers it.
#[derive(Debug)]
pub struct Coalescer<S> {
    pending: Mutex<Option<S>>,
    wake: Notify,
}

impl<S> Default for Coalescer<S> {
    fn default() -> Self {
        Self {
            pending: Mutex::new(None),
            wake: Notify::new(),
        }
    }
}

impl<S> Coalescer<S> {
    pub fn offer(&self, state: S) -> bool {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let schedule = pending.is_none();
        *pending = Some(state);
        drop(pending);
        if schedule {
            self.wake.notify_one();
        }
        schedule
    }

    pub fn take(&self) -> Option<S> {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

impl<S: Send + 'static> Coalescer<S> {
    pub fn flusher(
        self: Arc<Self>,
        interval: Duration,
        render: impl Fn(&S) + Send + Sync + 'static,
    ) -> OwnedTask<()> {
        OwnedTask::spawn("mobile-coalesced-watch", async move {
            loop {
                self.wake.notified().await;
                tokio::time::sleep(interval).await;
                if let Some(latest) = self.take() {
                    render(&latest);
                }
            }
        })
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
        let pending = Arc::new(Coalescer::<Arc<S>>::default());
        let render: Arc<dyn Fn(&S) + Send + Sync> =
            Arc::new(move |state: &S| deliver(snapshot(state)));
        let render_latest = Arc::clone(&render);
        let flusher = Arc::clone(&pending).flusher(interval, move |state: &Arc<S>| {
            render_latest(state.as_ref());
        });
        let first = AtomicBool::new(true);
        let subscription = cell.on_change_shared(move |state: &Arc<S>| {
            if first.swap(false, Ordering::AcqRel) {
                render(state.as_ref());
                return;
            }
            pending.offer(Arc::clone(state));
        });
        Ok(FeatureWatch::hold_flushed(subscription, flusher))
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
