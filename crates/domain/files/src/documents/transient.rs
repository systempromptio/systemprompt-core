//! Re-running a documents transaction that Postgres aborted as one side of a
//! deadlock (`40P01`) or a serialization conflict (`40001`).
//!
//! A document write holds `ROW EXCLUSIVE` on one documents table and asks for
//! another, so any session that locks those tables in the opposite order (DDL
//! that creates a missing index, an operator's `LOCK TABLE`, another writer)
//! can close a cycle with it. Postgres breaks the cycle by aborting one side,
//! and documents both codes as "retry the transaction". The aborted attempt was
//! rolled back and wrote nothing, so the whole transaction runs again from its
//! first statement through `systemprompt_database::retry_conflicts` under
//! [`DOCUMENT_CONFLICTS`]. The decision reads the SQLSTATE and nothing else.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use systemprompt_database::{ConflictRetry, SerializationConflict};
use systemprompt_storage::resilience::RetryConfig;

use super::blob_store::BlobStoreError;
use super::error::DocumentsError;

pub const DOCUMENT_CONFLICTS: ConflictRetry = ConflictRetry {
    operation: "documents transaction",
    config: RetryConfig {
        max_attempts: 5,
        base_delay: Duration::from_millis(25),
        max_delay: Duration::from_millis(400),
        jitter: true,
    },
};

impl SerializationConflict for DocumentsError {
    fn is_serialization_conflict(&self) -> bool {
        matches!(self, Self::Repository(error) if error.is_serialization_failure())
    }
}

impl SerializationConflict for BlobStoreError {
    fn is_serialization_conflict(&self) -> bool {
        matches!(self, Self::Repository(error) if error.is_serialization_failure())
    }
}
