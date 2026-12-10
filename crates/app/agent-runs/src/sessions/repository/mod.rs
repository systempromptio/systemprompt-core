//! [`SessionRepository`]: the `session_records`, `session_events`,
//! `session_transcript`, `session_control_queue` and `session_tool_grants`
//! queries.
//!
//! Writes that must commit together take the caller's connection, so the
//! service composes one transaction per append, decision or control.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub(crate) mod control;
mod device;
pub(crate) mod events;
mod grants;
pub(crate) mod records;
mod replay;
pub(crate) mod transcript;

use std::sync::Arc;

use sqlx::PgPool;
use systemprompt_database::DbPool;

pub use control::{QueuedControl, StoredControl};
pub use events::{SnapshotBounds, StoredEvent};
pub use records::rows::{NewSessionRecord, SessionRow};
pub use replay::{IndexBound, IndexedChange};

#[derive(Debug, Clone)]
pub struct SessionRepository {
    pool: Arc<PgPool>,
}

impl SessionRepository {
    #[must_use]
    pub fn new(db: &DbPool) -> Self {
        Self {
            pool: db.write_pool(),
        }
    }

    #[must_use]
    pub const fn from_pool(pool: Arc<PgPool>) -> Self {
        Self { pool }
    }

    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}
