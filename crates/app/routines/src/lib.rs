//! Scheduled routines: the wire types, the local clock, the sync store, the
//! proposal desk and credential references, over the routes a host supplies.
//!
//! Everything here is pure and has no server dependency, so the desktop and
//! phone clients link it as it is. Times are epoch milliseconds, as on the
//! wire.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod clock;
pub mod credentials;
pub mod error;
pub mod model;
pub mod proposals;
pub mod settings;
pub mod store;

pub use error::RoutinesError;
