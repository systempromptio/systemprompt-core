//! Scheduled routines: the wire types, the local clock, the sync store and
//! credential references, over the routes and labels a host supplies in a
//! [`RoutinesConfig`].
//!
//! Everything here is pure and has no server dependency, so the desktop and
//! phone clients link it as it is. Times are epoch milliseconds, as on the
//! wire.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod chats;
pub mod clock;
pub mod config;
pub mod credentials;
pub mod error;
pub mod farm;
pub mod model;
pub mod plans;
pub mod proposals;
pub mod settings;
pub mod store;

pub use config::RoutinesConfig;
pub use error::RoutinesError;
