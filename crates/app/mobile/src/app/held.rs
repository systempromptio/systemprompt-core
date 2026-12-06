//! The instances this app is signed in to, as the app manages them: list
//! them, switch the active one, remove one.
//!
//! A second instance is added by completing another sign-in
//! ([`App::sign_in`]) to its address, or by restoring its kept credential;
//! the session it establishes joins the others and becomes active. A
//! sign-in or restore to an instance already held by a live session is
//! refused with `MobileError::InstanceAlreadySignedIn`; remove it first. Every
//! feature surface handed out afterwards is built from the active session;
//! a surface already handed out keeps the session it was built from. Each
//! instance's credential stays in the vault under that instance's address,
//! so no credential is moved, copied or returned here.
//!
//! Removing an instance signs its session out: the push token is revoked,
//! the person's refresh family is revoked on the instance, and the device's
//! personal access token is forgotten on this device only. The instance does
//! not revoke that token: removed does not mean revoked.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_harness::client::session::SessionAction;

use super::App;
use crate::error::MobileError;
use crate::runtime;

/// One instance the app holds a session for. `signed_out` is set once that
/// session has ended (signed out, or its credential refused); it stays
/// listed until it is removed or signed in again.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignedInInstance {
    pub address: String,
    pub display_name: Option<String>,
    pub active: bool,
    pub signed_out: bool,
}

#[uniffi::export]
impl App {
    #[must_use]
    pub fn signed_in_instances(&self) -> Vec<SignedInInstance> {
        self.signed
            .all()
            .into_iter()
            .map(|(held, active)| SignedInInstance {
                address: held.address(),
                display_name: held.display_name(),
                active,
                signed_out: held.is_signed_out(),
            })
            .collect()
    }

    pub fn switch_instance(&self, address: String) -> Result<(), MobileError> {
        if self.signed.activate(&address) {
            Ok(())
        } else {
            Err(MobileError::NotSignedIn)
        }
    }

    pub async fn remove_instance(&self, address: String) -> Result<(), MobileError> {
        let held = self.signed.find(&address).ok_or(MobileError::NotSignedIn)?;
        let session = held.session().clone();
        runtime::run(async move {
            session.act(SessionAction::SignOut).await;
            Ok(())
        })
        .await?;
        self.signed.release(&held);
        Ok(())
    }
}
