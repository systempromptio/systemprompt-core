//! The signed-in session the feature surfaces are built from, and the slot
//! the composition keeps it in.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_harness::client::core::ClientContext;
use systemprompt_harness::client::session::Session as SessionMachine;

use crate::app::features::{Feature, compiled_features, phone_feature};
use crate::appearance::Branding;
use crate::error::MobileError;

#[derive(Debug)]
pub(crate) struct SignedIn {
    session: SessionMachine,
    branding: Arc<Branding>,
}

impl SignedIn {
    pub(crate) const fn new(session: SessionMachine, branding: Arc<Branding>) -> Self {
        Self { session, branding }
    }

    pub(crate) const fn session(&self) -> &SessionMachine {
        &self.session
    }

    pub(crate) const fn branding(&self) -> &Arc<Branding> {
        &self.branding
    }

    pub(crate) fn is_signed_out(&self) -> bool {
        self.session.state().signed_out.is_some()
    }

    pub(crate) fn context(&self) -> Result<ClientContext, MobileError> {
        if self.is_signed_out() {
            return Err(MobileError::NotSignedIn);
        }
        self.session.context().ok_or(MobileError::NotSignedIn)
    }

    pub(crate) fn context_for(&self, feature: Feature) -> Result<ClientContext, MobileError> {
        if !compiled_features().contains(&feature) {
            return Err(MobileError::FeatureNotAdmitted { feature });
        }
        if self.is_signed_out() {
            return Err(MobileError::NotSignedIn);
        }
        let context = self
            .session
            .context()
            .ok_or(MobileError::FeatureNotAdmitted { feature })?;
        context
            .require(phone_feature(feature))
            .map_err(|_not_admitted| MobileError::FeatureNotAdmitted { feature })?;
        Ok(context)
    }
}

#[derive(Debug, Default)]
pub(crate) struct SignedInSlot {
    current: Mutex<Option<Arc<SignedIn>>>,
}

impl SignedInSlot {
    pub(crate) fn current(&self) -> Option<Arc<SignedIn>> {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn hold(&self, signed_in: Arc<SignedIn>) {
        drop(
            self.current
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .replace(signed_in),
        );
    }

    pub(crate) fn release(&self, signed_in: &Arc<SignedIn>) {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if current
            .as_ref()
            .is_some_and(|held| Arc::ptr_eq(held, signed_in))
        {
            drop(current.take());
        }
    }

    pub(crate) fn clear(&self) {
        drop(
            self.current
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
        );
    }
}
