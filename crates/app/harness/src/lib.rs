//! `systemprompt-harness` — the device composition.
//!
//! The device composition, the member contract and its sink, the governor,
//! projection, update, the declared commands, the publishing of a host's
//! local sessions and the host-only person session, behind the `composition`
//! feature; the client state machines a phone links, behind `client`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "composition")]
pub mod command;
/// The device composition's contribution contract: device slots, the
/// contributions a member fills and their assembly.
#[cfg(feature = "composition")]
pub mod contract;
#[cfg(feature = "composition")]
pub mod device_sessions;
#[cfg(feature = "composition")]
pub mod extension;
#[cfg(feature = "composition")]
pub mod governance;
#[cfg(feature = "composition")]
pub mod members;
#[cfg(feature = "composition")]
pub mod person;
#[cfg(feature = "composition")]
pub mod projection;
#[cfg(feature = "composition")]
pub mod sync;
