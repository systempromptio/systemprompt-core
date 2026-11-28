//! The handle a change callback is registered under: the app keeps it for as
//! long as it wants changes and drops it, or cancels it, to stop them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_harness::client::core::Subscription as Registration;

/// A registered change callback. Dropping it, or calling `cancel`, stops the
/// callback; a change already being delivered still arrives.
#[derive(Debug, uniffi::Object)]
pub struct Subscription {
    registration: Mutex<Option<Registration>>,
}

impl Subscription {
    pub(crate) fn hold(registration: Registration) -> Arc<Self> {
        Arc::new(Self {
            registration: Mutex::new(Some(registration)),
        })
    }
}

#[uniffi::export]
impl Subscription {
    pub fn cancel(&self) {
        drop(
            self.registration
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
    }
}
