//! Scheduled routines: the wire types, the local clock, the sync store and credential references.
//!
//! Everything here is pure and has no server dependency, so the desktop and
//! phone clients link it as it is. Times are epoch milliseconds, as on the wire.

pub mod chats;
pub mod clock;
pub mod credentials;
pub mod error;
pub mod farm;
pub mod model;
pub mod proposals;
pub mod store;

pub use error::RoutinesError;
