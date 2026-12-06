//! The signed-in session the feature surfaces are built from, and the slot
//! the composition keeps it in.
//!
//! The session's streams follow the app without a task of their own: the
//! composition hands every foreground and background straight to the
//! machines' shared lifecycle, which every feature machine built from the
//! session watches. The person's UI session, taken once from the session
//! machine when it is established, is held here and never in the context the
//! feature surfaces are built from; no exported call hands out its token, and
//! the person's document edits reach it only through `PersonHold::call`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_device::accounts::PersonHold;
use systemprompt_harness::client::core::ClientContext;
use systemprompt_harness::client::session::Session as SessionMachine;

use crate::appearance::Branding;
use crate::error::MobileError;
use crate::session::PersonSessionState;

#[derive(Debug)]
pub(crate) struct SignedIn {
    session: SessionMachine,
    person: Option<PersonHold>,
    branding: Arc<Branding>,
}

impl SignedIn {
    pub(crate) const fn new(
        session: SessionMachine,
        person: Option<PersonHold>,
        branding: Arc<Branding>,
    ) -> Self {
        Self {
            session,
            person,
            branding,
        }
    }

    pub(crate) fn person_state(&self) -> PersonSessionState {
        match &self.person {
            None => PersonSessionState::Absent,
            Some(person) if person.is_held() => PersonSessionState::Held,
            Some(_) => PersonSessionState::Ended,
        }
    }

    #[cfg(feature = "documents")]
    pub(crate) fn person(&self) -> Option<PersonHold> {
        self.person.clone()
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
        self.session.context().ok_or(MobileError::NotSynced)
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
        let previous = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(signed_in);
        drop(previous);
    }

    pub(crate) fn release(&self, signed_in: &Arc<SignedIn>) {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if current
            .as_ref()
            .is_some_and(|held| Arc::ptr_eq(held, signed_in))
        {
            let ended = current.take();
            drop(current);
            drop(ended);
        }
    }

    pub(crate) fn clear(&self) {
        let ended = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(ended);
    }
}
