//! The search index reconfigure job.
//!
//! It rebuilds, in bounded batches, every index row built with a text-search
//! configuration other than `files.documents.search.textConfig`, from the
//! row's stored plain text. A row is absent from search until it is rebuilt.
//! Each batch commits on
//! its own, so an interrupted run resumes where it stopped, and a run with
//! nothing to rebuild costs one indexed probe.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_database::DbPool;
use systemprompt_traits::{Job, JobContext, JobResult, JobScope, ProviderError, ProviderResult};

use crate::FilesConfig;
use crate::documents::agents::{DocumentActor, act_as};
use crate::documents::repository::DocumentTextIndexRepository;

const BATCH: i64 = 200;

#[derive(Debug, Clone, Copy, Default)]
pub struct DocumentTextReconfigureJob;

impl DocumentTextReconfigureJob {
    pub async fn reconfigure(db: &DbPool, text_config: &str) -> ProviderResult<u64> {
        let index = DocumentTextIndexRepository::new(db);
        let mut rebuilt = 0;
        loop {
            let batch = index
                .reconfigure_batch(text_config, BATCH)
                .await
                .map_err(|error| ProviderError::Internal(Box::new(error)))?;
            rebuilt += batch;
            if batch < BATCH.unsigned_abs() {
                return Ok(rebuilt);
            }
        }
    }

    async fn run(ctx: &JobContext) -> ProviderResult<JobResult> {
        let documents = ctx.get::<Arc<FilesConfig>>()?.documents_config().clone();
        if !documents.is_enabled() {
            return Ok(JobResult::success().with_message("document store disabled"));
        }
        let started = std::time::Instant::now();
        let rebuilt =
            Self::reconfigure(ctx.get::<DbPool>()?, &documents.search.text_config).await?;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if rebuilt > 0 {
            tracing::info!(rebuilt, duration_ms, "Document search index reconfigured");
        }
        Ok(JobResult::success()
            .with_stats(rebuilt, 0)
            .with_duration(duration_ms))
    }
}

#[async_trait]
impl Job for DocumentTextReconfigureJob {
    fn name(&self) -> &'static str {
        "document_text_reconfigure"
    }

    fn description(&self) -> &'static str {
        "Rebuilds search index rows built with another text-search configuration"
    }

    fn schedule(&self) -> &'static str {
        "0 */10 * * * *"
    }

    fn scope(&self) -> JobScope {
        JobScope::Cluster
    }

    async fn execute(&self, ctx: &JobContext) -> ProviderResult<JobResult> {
        act_as(DocumentActor::system(self.name()), Self::run(ctx)).await
    }
}
