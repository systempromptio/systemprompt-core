//! `systemprompt-device` — device identity and trust.
//!
//! Sign-in, keyrings, the configuration and policy stores, manifest fetch,
//! verification, acceptance and apply, the ledgers, the control downlink of
//! the local sessions it runs and the platform modules of a governed device.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod accounts;
pub mod client;
pub mod control;
pub mod platform;
pub mod protocol;
pub mod secure;
pub mod updater;
pub mod view;
