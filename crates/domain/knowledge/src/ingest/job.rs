//! The `knowledge_index` job: the indexer, run by core's scheduler.
//!
//! The scheduler runs a cluster job on one replica at a time. The job reads the
//! indexer the knowledge extension placed in the job dependencies; an instance
//! that placed none (no knowledge extension, no database) reports that it is
//! idle rather than failing, and an indexer without an embedder still cuts
//! documents so the text search sees them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_provider_contracts::{Job, JobContext, JobResult, ProviderError};

use super::indexer::Indexer;

pub const JOB_NAME: &str = "knowledge_index";

/// The scheduler entry that runs [`Indexer::run`] every two minutes.
#[derive(Debug, Clone, Copy, Default)]
pub struct KnowledgeIndexJob;

#[async_trait::async_trait]
impl Job for KnowledgeIndexJob {
    fn name(&self) -> &'static str {
        JOB_NAME
    }

    fn description(&self) -> &'static str {
        "Chunks and embeds the knowledge base documents that were written"
    }

    fn schedule(&self) -> &'static str {
        "0 */2 * * * *"
    }

    async fn execute(&self, ctx: &JobContext) -> Result<JobResult, ProviderError> {
        let Some(indexer) = ctx.find::<Indexer>() else {
            return Ok(JobResult::success().with_message("no knowledge index is configured"));
        };
        let report = indexer
            .run_as(&ctx.actor().user_id)
            .await
            .map_err(|error| ProviderError::Internal(Box::new(error)))?;
        let processed = report.indexed + report.purged + report.embedded;
        Ok(JobResult::success()
            .with_stats(processed as u64, report.rejected as u64)
            .with_message(report.summary()))
    }
}
