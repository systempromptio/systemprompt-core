//! The signed-in session over the harness session machine: who is signed in,
//! the trust of the instance's manifest key, the manifest sync and the
//! instance's appearance, home, and sign-out. What the applied policy admits
//! is read with `App::feature_admission`, again on every session change.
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
    KeyTrust, SessionListener, SessionSnapshot, SessionUser, SignedOut, SyncFault, SyncState,
    SyncStop,
};

use std::sync::Arc;

use systemprompt_harness::client::session::SessionAction;

use crate::app::{SignedIn, SignedInSlot};
use crate::appearance::Appearance;
use crate::error::MobileError;
use crate::features::{self, FeatureWatch};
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

    pub async fn watch(
        &self,
        listener: Arc<dyn SessionListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        let branding = Arc::clone(self.signed.branding());
        features::watch(
            self.signed.session().cell().clone(),
            move |state| SessionSnapshot::of(state, branding.appearance(&state.instance)),
            move |state| listener.changed(state),
        )
        .await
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

    pub fn home(&self) -> Result<Arc<Home>, MobileError> {
        Ok(Home::open(&self.signed.context()?))
    }
}
