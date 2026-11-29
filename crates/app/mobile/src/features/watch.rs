//! [`FeatureWatch`]: one registered change callback of any exported machine:
//! sign-in, the session, home and every feature surface.
//!
//! A callback is registered on the library's runtime and every action runs
//! there, so the first call (with the current state) and every later one
//! arrive on a runtime worker thread, never on the thread that registered
//! it, and in the order the machine reported them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Arc, Mutex, PoisonError};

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
