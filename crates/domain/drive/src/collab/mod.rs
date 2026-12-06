//! Live documents held as Loro replicas, read into typed models a native
//! editor draws and written through typed operations that produce the
//! updates the collab routes carry.
//!
//! The containers are the ones core's engine (`systemprompt-files`,
//! `engine::loro`) and the web workspace editor write, so a native replica
//! converges with both: a text document is the root movable list `blocks`
//! of block maps `{id, kind, text}` (a table adds `props` and `rows`), a
//! workbook the root list `sheets` and a deck the root list `slides`. A
//! [`LiveReplica`] is opened from a join's snapshot under the engine peer the
//! session assigned; [`LiveReplica::take_update`] answers the operations this
//! peer has not sent yet, and [`LiveReplica::apply_update`] imports another
//! replica's update and answers the [`LiveChanges`] a view rebuilds.
//! [`session`] is the pure state machine of one live session over the
//! collab routes: the host feeds it events and carries out the effects it
//! answers. [`markdown`] writes a live text document as the Markdown its
//! checkpoint lands.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod access;
mod changes;
pub mod deck;
mod error;
pub mod markdown;
mod replica;
pub mod rich;
pub mod session;
pub mod sheet;

pub use changes::LiveChanges;
pub use error::LiveModelError;
pub use replica::LiveReplica;
