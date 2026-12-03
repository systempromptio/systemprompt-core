//! The relay link behind the [`DesktopLink`] seam, and the binding's way to a
//! [`RemoteControl`] over it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use super::RelayDesktopLink;
use super::kept::MemoryDesktopVault;
use super::web::WebRelay;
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

// Why: the phone's remote control over the real relay; the pairing is kept in
// this process until a platform vault is joined.
#[uniffi::export]
#[must_use]
pub fn relay_remote_control() -> Arc<RemoteControl> {
    let link = RelayDesktopLink::new(Arc::new(WebRelay), Arc::new(MemoryDesktopVault::default()));
    let paired = link.is_paired();
    RemoteControl::new(Arc::new(link), paired)
}
