//! `systemprompt-harness` — the device composition.
//!
//! The device composition, the member contract and its sink, the governor,
//! projection, update and the declared commands.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "client")]
pub mod client;
pub mod command;
pub mod extension;
pub mod governance;
pub mod members;
pub mod projection;
pub mod sync;
