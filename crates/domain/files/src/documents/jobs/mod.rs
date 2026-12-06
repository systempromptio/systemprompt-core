//! Scheduled maintenance for the document store.
//!
//! [`DocumentBlobGcJob`] deletes blobs no revision or edit session has
//! referenced for the configured grace period; [`DocumentPresenceSweepJob`]
//! removes expired presence rows and write acknowledgements past their
//! seven-day replay window; [`DocumentCollabUpdateSweepJob`] deletes the
//! update log of closed edit sessions; with `collab`,
//! `DocumentCollabReaperJob` settles and closes edit sessions left idle with
//! no editor present; [`DocumentTrashPurgeJob`] hard-deletes
//! documents trashed longer than the retention period;
//! [`DocumentAgentReadRetentionJob`] deletes agent read audit rows past
//! their retention window in bounded batches;
//! [`DocumentNodeIdsBackfillJob`] mints node ids for revisions written before
//! ids existed, once per release; [`DocumentMediaBackfillJob`] admits the
//! images named by revisions written before admissions were recorded;
//! [`DocumentTextReconfigureJob`] rebuilds search index rows built with
//! another text-search configuration. All
//! are cluster-scoped and contributed by the files member's `contribute`. Each
//! run builds its repositories from the job context's `DbPool` and takes file
//! storage from the context's `Arc<dyn FileStorage>` kernel seed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod agent_read_retention;
mod blob_gc;
#[cfg(feature = "collab")]
mod collab_reaper;
mod collab_update_sweep;
mod media_backfill;
mod node_ids_backfill;
mod presence_sweep;
mod text_reconfigure;
mod trash_purge;

pub use agent_read_retention::DocumentAgentReadRetentionJob;
pub use blob_gc::DocumentBlobGcJob;
#[cfg(feature = "collab")]
pub use collab_reaper::DocumentCollabReaperJob;
pub use collab_update_sweep::DocumentCollabUpdateSweepJob;
pub use media_backfill::DocumentMediaBackfillJob;
pub use node_ids_backfill::{BackfillReport, DocumentNodeIdsBackfillJob};
pub use presence_sweep::DocumentPresenceSweepJob;
pub use text_reconfigure::DocumentTextReconfigureJob;
pub use trash_purge::DocumentTrashPurgeJob;
