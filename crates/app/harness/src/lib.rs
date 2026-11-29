//! `systemprompt-harness` — the device composition.
//!
//! The device composition, the member contract and its sink, the governor,
//! projection, update and the declared commands, behind the `composition`
//! feature; the client state machines a phone links, behind `client`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "composition")]
pub mod command;
#[cfg(feature = "composition")]
pub mod extension;
#[cfg(feature = "composition")]
pub mod governance;
#[cfg(feature = "composition")]
pub mod members;
#[cfg(feature = "composition")]
pub mod projection;
#[cfg(feature = "composition")]
pub mod sync;
pub mod theme;
