//! The signed-in sessions the feature surfaces are built from, and their slot.
//!
//! The composition keeps them one per instance, keyed by the instance's
//! address, one of them active. A sign-in or restore step to an instance
//! takes the instance's claim first ([`SignedInSlot::claim`]), under the same
//! lock that holds the sessions: it is refused while the instance's held
//! session is live or another step to it is in flight, and the claim lasts
//! until that step has finished, holding its session when it establishes one,
//! and is released when the step ends however it ends (the guard's drop). So
//! two sign-ins to one instance never both complete, the stored credential is
//! never overwritten under a live session and no refresh family is orphaned. A
//! session that has already ended is replaced by the next sign-in to its
//! instance; releasing the active one makes the first remaining one active.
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

    pub(crate) fn address(&self) -> String {
        self.session.state().instance.address
    }

    pub(crate) fn display_name(&self) -> Option<String> {
        self.session.state().instance.display_name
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
struct Held {
    sessions: Vec<Arc<SignedIn>>,
    active: Option<usize>,
    claimed: Vec<String>,
}

impl Held {
    fn position(&self, address: &str) -> Option<usize> {
        self.sessions
            .iter()
            .position(|held| held.address() == address)
    }

    fn holds_live(&self, address: &str) -> bool {
        self.position(address)
            .and_then(|at| self.sessions.get(at))
            .is_some_and(|kept| !kept.is_signed_out())
    }

    fn take(&mut self, at: usize) -> Arc<SignedIn> {
        let taken = self.sessions.remove(at);
        self.active = match self.active {
            Some(active) if active == at => (!self.sessions.is_empty()).then_some(0),
            Some(active) if active > at => Some(active - 1),
            other => other,
        };
        taken
    }
}

#[derive(Debug, Default)]
pub(crate) struct SignedInSlot {
    held: Mutex<Held>,
}

impl SignedInSlot {
    pub(crate) fn current(&self) -> Option<Arc<SignedIn>> {
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.active
            .and_then(|at| held.sessions.get(at))
            .map(Arc::clone)
    }

    pub(crate) fn hold(&self, signed_in: Arc<SignedIn>) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let previous = held.position(&signed_in.address()).map(|at| held.take(at));
        held.sessions.push(signed_in);
        held.active = Some(held.sessions.len() - 1);
        drop(held);
        drop(previous);
    }

    pub(crate) fn release(&self, signed_in: &Arc<SignedIn>) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let ended = held
            .sessions
            .iter()
            .position(|kept| Arc::ptr_eq(kept, signed_in))
            .map(|at| held.take(at));
        drop(held);
        drop(ended);
    }

    pub(crate) fn all(&self) -> Vec<(Arc<SignedIn>, bool)> {
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.sessions
            .iter()
            .enumerate()
            .map(|(at, kept)| (Arc::clone(kept), held.active == Some(at)))
            .collect()
    }

    pub(crate) fn find(&self, address: &str) -> Option<Arc<SignedIn>> {
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.position(address)
            .and_then(|at| held.sessions.get(at))
            .map(Arc::clone)
    }

    pub(crate) fn claim(self: &Arc<Self>, address: String) -> Result<SignInClaim, MobileError> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if held.claimed.contains(&address) || held.holds_live(&address) {
            return Err(MobileError::InstanceAlreadySignedIn);
        }
        held.claimed.push(address.clone());
        drop(held);
        Ok(SignInClaim {
            slot: Arc::clone(self),
            address,
        })
    }

    fn unclaim(&self, address: &str) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.claimed.retain(|claimed| claimed != address);
    }

    pub(crate) fn activate(&self, address: &str) -> bool {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(at) = held.position(address) else {
            return false;
        };
        held.active = Some(at);
        true
    }

    pub(crate) fn clear(&self) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let ended = std::mem::take(&mut held.sessions);
        held.active = None;
        drop(held);
        drop(ended);
    }
}

#[derive(Debug)]
pub(crate) struct SignInClaim {
    slot: Arc<SignedInSlot>,
    address: String,
}

impl Drop for SignInClaim {
    fn drop(&mut self) {
        self.slot.unclaim(&self.address);
    }
}
