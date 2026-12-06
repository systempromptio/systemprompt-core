//! The capture ledger lookup an operator backfill reads before it re-emits a
//! landed revision.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_identifiers::DocumentRevisionId;

use super::errors::CaptureLedgerError;

/// Answers which landed revisions the brain's capture pipeline has read.
///
/// A revision counts as read when a `document.revision.landed` event naming
/// it has a finished result under the brain's current pipeline version and a
/// filter gathered it, ignored it or its candidates were rejected. A result
/// under an earlier version, an unfinished claim, and a `no_filter`,
/// `failed` or `abandoned` result do not count, and with no recorded
/// version nothing counts. The answer covers the result ledger's retention
/// window.
/// The `brain` member provides it as [`DynCaptureLedger`]; it answers
/// [`CaptureLedgerError::Unavailable`] while the brain is disabled.
///
/// `#[async_trait]` keeps the trait dyn-compatible.
#[async_trait::async_trait]
pub trait CaptureLedger: Send + Sync {
    async fn read_revisions(
        &self,
        revisions: &[DocumentRevisionId],
    ) -> Result<Vec<DocumentRevisionId>, CaptureLedgerError>;
}

pub type DynCaptureLedger = Arc<dyn CaptureLedger>;
