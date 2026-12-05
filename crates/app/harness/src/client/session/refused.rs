//! A manifest the instance refuses to this host by name: the session ends and
//! the sign-in names why, so the person reads "this instance does not serve
//! this app" or "your account is not enabled for this app" instead of an
//! empty app.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::accounts::PersonHold;

use super::Session;
use super::state::{PersonEnded, SignOutReason, SignedOut, SyncState, SyncStop};
use crate::client::core::Phase;
use crate::client::sign_in::{SignInFault, SignInStep};

impl Session {
    pub(super) fn host_refused(&self, fault: SignInFault) {
        if self.state().signed_out.is_some() {
            return;
        }
        let parts = &self.inner.parts;
        // Why: the kept credential reaches nothing this app can use; keeping
        // it would restore into the same refusal on every launch.
        let person = if parts.person.as_ref().is_some_and(PersonHold::end_locally) {
            PersonEnded::LocalOnly
        } else {
            PersonEnded::NotHeld
        };
        let credential_removed = parts.platform.vault.forget(&parts.facts.address).is_ok();
        let ended = self.inner.context.lock().take();
        if let Some(context) = ended {
            context.revoke();
        }
        drop(self.inner.watcher.lock().take());
        self.inner.cell.update(|state| {
            state.phase = Phase::Content;
            state.sync = SyncState::Stopped(SyncStop::SignedOut);
            state.signed_out = Some(SignedOut {
                reason: SignOutReason::CredentialRefused,
                credential_removed,
                push_token_revoked: false,
                person,
            });
        });
        let paths = parts.paths.clone();
        parts.sign_in.update(|state| {
            state.step = SignInStep::Options { paths };
            state.phase = Phase::Error(fault);
            state.signed_out = Some(SignOutReason::CredentialRefused);
        });
    }
}
