//! Publishing a local session's log to the instance.
//!
//! In the two local modes the engine is not the record of its sessions: the
//! instance is. Each event is first appended to a local [`Journal`] with the
//! next number of the session's log, then a [`Publisher`] uploads the journal
//! in order to the instance's ingest ([`Ingest`]). The instance answers with
//! the highest cursor it holds; everything at or below it is trimmed from the
//! journal, so the journal is a buffer of what the instance has not yet
//! acknowledged and never a second copy of a session.
//!
//! An upload is resumable and idempotent. After a disconnect, or an answer
//! lost on the way back, the publisher sends again from the first event the
//! instance has not acknowledged; the instance skips what it already holds,
//! so its log has no gap and no duplicate. Whether the instance can be
//! reached is a state a client reads ([`PublishState::Offline`]), not a
//! silent stall.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod error;
mod ingest;
mod journal;
mod publisher;
mod state;

pub use error::PublishError;
pub use ingest::{DynIngest, Ingest, IngestError, PublishRefusal};
pub use journal::Journal;
pub use publisher::{PUBLISH_BATCH, Publisher};
pub use state::PublishState;
