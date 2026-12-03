//! The relay link behind the [`DesktopLink`] seam, and the binding's ways to
//! a [`RemoteControl`] over it.
//!
//! [`relay_remote_control`] keeps the pairing in this process only;
//! [`App::remote_control`] keeps it in the platform's secret storage: the
//! sealed-file store on Android, the Keychain on iOS, and on a host build
//! this process's memory.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use super::RelayDesktopLink;
use super::kept::{DesktopVault, MemoryDesktopVault};
use super::vault::SealedDesktopVault;
use super::web::WebRelay;
use crate::app::App;
use crate::remote::control::RemoteControl;
use crate::remote::link::{DesktopLink, LinkEvent, LinkFuture, RemoteAnswer, RemoteRequest};
use crate::remote::pairing::DesktopPairing;

impl DesktopLink for RelayDesktopLink {
    fn pair(&self, pairing: &DesktopPairing, phone_name: &str) -> LinkFuture<'_, ()> {
        let pairing = pairing.clone();
        let phone_name = phone_name.to_owned();
        Box::pin(async move { self.pair_now(&pairing, &phone_name).await })
    }

    fn connect(&self) -> LinkFuture<'_, ()> {
        Box::pin(self.connect_now())
    }

    fn call(&self, request: RemoteRequest) -> LinkFuture<'_, RemoteAnswer> {
        Box::pin(self.call_now(request))
    }

    fn next(&self) -> LinkFuture<'_, Option<LinkEvent>> {
        Box::pin(self.next_now())
    }

    fn forget(&self) -> LinkFuture<'_, ()> {
        Box::pin(self.forget_now())
    }
}

fn control_over(vault: Arc<dyn DesktopVault>) -> Arc<RemoteControl> {
    let link = RelayDesktopLink::new(Arc::new(WebRelay), vault);
    let paired = link.is_paired();
    RemoteControl::new(Arc::new(link), paired)
}

// Why: the phone's remote control over the real relay with the pairing kept in
// this process; `App::remote_control` keeps it across launches.
#[uniffi::export]
#[must_use]
pub fn relay_remote_control() -> Arc<RemoteControl> {
    control_over(Arc::new(MemoryDesktopVault::default()))
}

#[uniffi::export]
impl App {
    #[must_use]
    pub fn remote_control(&self) -> Arc<RemoteControl> {
        control_over(Arc::new(SealedDesktopVault::new(
            crate::platform::pairing_store(self),
        )))
    }
}
