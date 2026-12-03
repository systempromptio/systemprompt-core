//! `systemprompt-relay`: the remote-control relay's domain.
//!
//! A person's desktops and phones each hold one socket to the relay. What
//! they say to each other is end-to-end encrypted, so the relay routes opaque
//! envelopes by peer id and never holds a key that opens them.
//!
//! - [`ids`]: peer ids, device, pairing and grant ids, the kind of end.
//! - [`envelope`]: the relay's view of an envelope and its control frames.
//! - [`config`]: the typed limits.
//! - [`credential`]: the bearer secrets the relay issues, kept as hashes.
//! - [`hub`]: in-process routing, presence, the rings and the rate limit.
//! - [`store`]: the storage port; [`repository`] is it over Postgres.
//! - [`sweeper`], [`audit`], [`hint`], [`clock`]: revocation, events, the
//!   desktop change hint and injected time.
//! - [`schema`], [`extension`]: the declarative tables and the member.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod audit;
pub mod clock;
pub mod config;
pub mod credential;
pub mod envelope;
pub mod extension;
pub mod hint;
pub mod hub;
pub mod ids;
pub mod repository;
pub mod schema;
pub mod store;
pub mod sweeper;

pub use config::RelayLimits;
pub use extension::RelayExtension;
pub use hub::RelayHub;
pub use repository::PgRelayStore;
pub use store::{RelayStore, RelayStoreError};
