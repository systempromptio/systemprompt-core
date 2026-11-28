//! The signed-in session over the harness session machine: who is signed in,
//! the trust of the instance's manifest key, the manifest sync and the
//! features its policy admits, the instance's appearance, home, and
//! sign-out.
//!
//! The first manifest key is offered for trust before anything is applied
//! (`accept_key`); a manifest signed by another key stops the sync until
//! `accept_changed_key`. Signing out revokes the device's push token,
//! removes the sealed credential and returns the sign-in to its options; the
//! composition then gives out no session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod home;
mod state;

pub use home::{Home, HomeListener, HomeSnapshot};
pub use state::{
    FeatureAdmission, KeyTrust, SessionListener, SessionSnapshot, SessionUser, SignedOut,
    SyncFault, SyncState, SyncStop,
};

use std::sync::Arc;

use systemprompt_harness::client::session::SessionAction;

use crate::app::{Feature, SignedIn, SignedInSlot, Subscription};
use crate::appearance::Appearance;
use crate::error::MobileError;
use crate::runtime;

/// The signed-in session the app was given by `App::session`.
#[derive(Debug, uniffi::Object)]
pub struct Session {
    signed: Arc<SignedIn>,
    slot: Arc<SignedInSlot>,
}

impl Session {
    pub(crate) fn of(signed: Arc<SignedIn>, slot: Arc<SignedInSlot>) -> Arc<Self> {
        Arc::new(Self { signed, slot })
    }

    async fn act(&self, action: SessionAction) -> Result<(), MobileError> {
        let session = self.signed.session().clone();
        runtime::run(async move {
            session.act(action).await;
            Ok(())
        })
        .await
    }
}

#[uniffi::export]
impl Session {
    #[must_use]
    pub fn state(&self) -> SessionSnapshot {
        let state = self.signed.session().state();
        let appearance = self.signed.branding().appearance(&state.instance);
        SessionSnapshot::of(&state, appearance)
    }

    #[must_use]
    pub fn appearance(&self) -> Appearance {
        self.state().appearance
    }

    pub fn watch(&self, listener: Arc<dyn SessionListener>) -> Arc<Subscription> {
        let branding = Arc::clone(self.signed.branding());
        Subscription::hold(self.signed.session().cell().on_change(move |state| {
            let appearance = branding.appearance(&state.instance);
            listener.changed(SessionSnapshot::of(state, appearance));
        }))
    }

    pub async fn accept_key(&self) -> Result<(), MobileError> {
        self.act(SessionAction::AcceptKey).await
    }

    pub async fn accept_changed_key(&self) -> Result<(), MobileError> {
        self.act(SessionAction::AcceptChangedKey).await
    }

    pub async fn sync(&self) -> Result<(), MobileError> {
        self.act(SessionAction::Sync).await
    }

    pub async fn sign_out(&self) -> Result<(), MobileError> {
        self.act(SessionAction::SignOut).await?;
        self.slot.release(&self.signed);
        Ok(())
    }

    #[must_use]
    pub fn admits(&self, feature: Feature) -> bool {
        self.signed.context_for(feature).is_ok()
    }

    pub fn home(&self) -> Result<Arc<Home>, MobileError> {
        Ok(Home::open(&self.signed.context()?))
    }
}
