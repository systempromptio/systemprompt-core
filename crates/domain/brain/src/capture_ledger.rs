//! The brain's [`CaptureLedger`], answered from the result ledger.
//!
//! It reports which landed revisions the capture pipeline has read under its
//! current (latest recorded) pipeline version, through the bound handle, and
//! answers [`CaptureLedgerError::Unavailable`] while the handle is unbound (the
//! profile disables the brain).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::brain::{CaptureLedger, CaptureLedgerError};
use systemprompt_identifiers::DocumentRevisionId;

use crate::handle::BrainHandleSlot;

#[derive(Debug, Clone)]
pub(crate) struct BoundCaptureLedger(pub(crate) Arc<BrainHandleSlot>);

#[async_trait]
impl CaptureLedger for BoundCaptureLedger {
    async fn read_revisions(
        &self,
        revisions: &[DocumentRevisionId],
    ) -> Result<Vec<DocumentRevisionId>, CaptureLedgerError> {
        let handle = self.0.get().ok_or(CaptureLedgerError::Unavailable)?;
        if revisions.is_empty() {
            return Ok(Vec::new());
        }
        let repositories = handle.repositories();
        let Some(version) = repositories.pipeline_versions.current_version().await? else {
            return Ok(Vec::new());
        };
        Ok(repositories
            .event_results
            .list_read_revisions(revisions, &version)
            .await?)
    }
}
