//! Remote control from the phone: pair with a desktop by its code, follow
//! its sessions through the relay and act on them.
//!
//! [`read_desktop_pairing`] reads the code the desktop shows (scanned or
//! typed). [`RemoteControl`] pairs over a [`DesktopLink`], connects and
//! reconnects ([`RemoteConnection`]), keeps the desktop's sessions in the
//! phone model and sends prompts, answers, decisions and stops. The link
//! itself (relay sockets, Noise channels, resume) is the protocol crate's;
//! this module codes against its seam. Signing the phone in to the instance
//! the code names goes through `SignIn`, core OAuth's browser path.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod connection;
mod control;
mod link;
mod pairing;
mod surface;

pub use connection::{RemoteConnection, RemotePhase, RemoteSignal};
pub use control::RemoteControl;
pub use link::{
    DesktopLink, LinkEvent, LinkFault, LinkFuture, PairingRejection, RemoteAnswer, RemoteRefusal,
    RemoteRequest,
};
pub use pairing::{DesktopPairing, PairingRefusal, read_desktop_pairing};
pub use surface::{RemoteFault, RemoteListener, RemoteSnapshot};
