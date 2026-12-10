//! The session model of the engine, kept in memory.
//!
//! A [`Store`] holds projects, sessions (with subagent children), messages,
//! their parts, per-session todo lists and per-session artifacts, as the
//! read models of `systemprompt_models::session`. It is a working copy: the
//! instance's record is the only durable store, and a caller rebuilds a
//! session from the record's changes with [`Store::restore`] or
//! [`Store::restore_recorded`]. Every method is synchronous and short; async
//! callers wrap them in `spawn_blocking`. Each write is published on a
//! broadcast change feed ([`Store::subscribe`]) so a UI can render from a
//! single stream instead of polling.
//!
//! Identifiers ([`ProjectId`], [`SessionId`], [`MessageId`], [`PartId`]) are
//! prefixed strings that sort in creation order, which is the order the store
//! returns messages and parts in.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod change;
mod error;
mod handle;
mod id;
mod state;

pub use change::Change;
pub use error::{Result, StoreError};
pub use handle::{ArtifactEdit, Recorded, Store};
pub use id::{CallId, IdClock, IdError, MessageId, PartId, ProjectId, SessionId, now_ms};
