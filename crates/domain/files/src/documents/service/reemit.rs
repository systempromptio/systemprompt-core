//! The operator's capture backfill.
//!
//! It re-emits `document.revision.landed` for the head revisions of live
//! documents the brain's capture pipeline has not read, so documents imported
//! or seeded before a capture filter existed are read once.
//!
//! The scope is a folder's live subtree (the descendant read the
//! `document-folder-ids` conferral offers), an owner,
//! or both, walked in document id order and bounded by `limit` events. A
//! head the [`CaptureLedger`] reports read is skipped, so a second run after
//! the pipeline drains emits nothing. Each event is built by the landing's own
//! construction with `reemitted_by` naming the operator, and is emitted in a
//! transaction that re-reads the head under a share lock: a document whose
//! head moved or that was trashed since the scan is skipped, since its own
//! landing already emitted. The backfill refuses when the brain sink is
//! unavailable, the same check a landing makes, instead of recording nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;

use systemprompt_extension::BrainSinkError;
use systemprompt_extension::brain::{CaptureLedger, CaptureLedgerError};
use systemprompt_identifiers::{DocumentFolderId, DocumentId, DocumentRevisionId, UserId};
use systemprompt_traits::RepositoryError;

use super::DocumentService;
use super::brain_notice::landed_event;
use crate::documents::error::DocumentsError;
use crate::documents::models::Document;
use crate::documents::repository::{DocumentRepository, HeadScan};

const PAGE: i64 = 200;

#[derive(Debug, Clone)]
pub struct ReemitScope {
    pub folder: Option<DocumentFolderId>,
    pub owner: Option<UserId>,
    pub limit: u32,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReemitReport {
    pub scanned: u64,
    pub skipped: u64,
    pub emitted: u64,
    pub would_emit: u64,
}

impl ReemitReport {
    const fn chosen(&self) -> u64 {
        self.emitted + self.would_emit
    }
}

struct PageRun<'a> {
    ledger: &'a dyn CaptureLedger,
    operator: &'a UserId,
    dry_run: bool,
    limit: u64,
}

/// Why the capture backfill stopped.
#[derive(Debug, thiserror::Error)]
pub enum ReemitError {
    #[error("name a folder, an owner or both")]
    Unscoped,
    #[error("the capture ledger could not be read")]
    Ledger(#[from] CaptureLedgerError),
    #[error(transparent)]
    Documents(#[from] DocumentsError),
    #[error("the document store could not be read")]
    Repository(#[from] RepositoryError),
}

impl DocumentService {
    pub async fn reemit_landed(
        &self,
        scope: &ReemitScope,
        ledger: &dyn CaptureLedger,
        operator: &UserId,
    ) -> Result<ReemitReport, ReemitError> {
        if scope.folder.is_none() && scope.owner.is_none() {
            return Err(ReemitError::Unscoped);
        }
        if !self.brain.is_available() {
            return Err(DocumentsError::from(BrainSinkError::Unavailable).into());
        }
        let folders = match &scope.folder {
            Some(root) => Some(self.repos.folders.subtree_folder_ids(root).await?),
            None => None,
        };
        if folders.as_ref().is_some_and(Vec::is_empty) {
            return Ok(ReemitReport::default());
        }
        let limit = u64::from(scope.limit);
        let mut report = ReemitReport::default();
        let mut after: Option<DocumentId> = None;
        while report.chosen() < limit {
            let page = self
                .repos
                .documents
                .list_head_documents(HeadScan {
                    folders: folders.as_deref(),
                    owner: scope.owner.as_ref(),
                    after: after.as_ref(),
                    limit: PAGE,
                })
                .await?;
            let Some(last) = page.last() else {
                break;
            };
            after = Some(last.id.clone());
            let run = PageRun {
                ledger,
                operator,
                dry_run: scope.dry_run,
                limit,
            };
            self.reemit_page(&page, &run, &mut report).await?;
        }
        tracing::info!(
            operator = %operator,
            scanned = report.scanned,
            skipped = report.skipped,
            emitted = report.emitted,
            would_emit = report.would_emit,
            dry_run = scope.dry_run,
            "Document capture backfill ran"
        );
        Ok(report)
    }

    async fn reemit_page(
        &self,
        page: &[Document],
        run: &PageRun<'_>,
        report: &mut ReemitReport,
    ) -> Result<(), ReemitError> {
        let heads: Vec<DocumentRevisionId> = page
            .iter()
            .filter_map(|document| document.head_revision_id.clone())
            .collect();
        let read: HashSet<DocumentRevisionId> = run
            .ledger
            .read_revisions(&heads)
            .await?
            .into_iter()
            .collect();
        for document in page {
            if report.chosen() >= run.limit {
                break;
            }
            report.scanned += 1;
            let Some(head) = document.head_revision_id.as_ref() else {
                continue;
            };
            if read.contains(head) {
                report.skipped += 1;
            } else if run.dry_run {
                report.would_emit += 1;
            } else if self.reemit_one(document, head, run.operator).await? {
                report.emitted += 1;
            } else {
                report.skipped += 1;
            }
        }
        Ok(())
    }

    async fn reemit_one(
        &self,
        document: &Document,
        head: &DocumentRevisionId,
        operator: &UserId,
    ) -> Result<bool, ReemitError> {
        let Some(revision) = self.repos.revisions.find(head).await? else {
            return Ok(false);
        };
        let event = landed_event(document, &revision, Some(operator))?;
        let mut tx = self.repos.documents.begin().await?;
        let current = DocumentRepository::lock_head(&mut tx, &document.id).await?;
        if current.as_ref() != Some(head) {
            tx.rollback().await.map_err(RepositoryError::from)?;
            return Ok(false);
        }
        self.brain
            .emit(&mut tx, &event)
            .await
            .map_err(DocumentsError::from)?;
        tx.commit().await.map_err(RepositoryError::from)?;
        Ok(true)
    }
}
