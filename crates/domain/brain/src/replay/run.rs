//! [`ReplayService::dry_run`]: replays the events a [`ReplayScope`] owns
//! over a window, on the declarations and under the pipeline version a
//! [`DryRun`] supplies, on one transaction that is always rolled back, then
//! diffs every fact a stored candidate landed on, unchanged ones included,
//! against the stored ones.
//!
//! Extraction model calls do happen. A run is refused once the day's
//! extraction budget is spent, and is capped by `max_events` and by an
//! eighth of the daily token budget or what is left of it, whichever is
//! smaller (a proposal replay is two runs). That cap is reserved in the same
//! token ledger live extraction draws from before the first call, under a
//! lock, so concurrent runs cannot overspend; nothing the calls record
//! survives the rollback, and the reservation is settled to the run's spend
//! whether the rollback succeeds or not.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::Utc;
use sqlx::{Acquire, PgConnection};
use systemprompt_events::services::durable::{OutboxConsumer, OutboxReplayWindow, ReplayItem};
use systemprompt_extension::brain::{AnalysisWindow, BrainModelClient};
use systemprompt_identifiers::{BrainFactId, PipelineVersion};
use systemprompt_manifest::profile::BrainProfile;
use systemprompt_models::brain::{
    BRAIN_CONSUMER, BRAIN_EVENT_VERSION, BrainDocs, BrainEvent, ProposalBody, ReplayReport,
    SynonymsDoc,
};

use super::budget::{CountingModel, reserve_budget, settle_spend};
use super::diff;
use super::store::ReplayRepository;
use crate::error::BrainResult;
use crate::pipeline::{BatchContext, BrainPipeline, PipelineSeams, ProcessOutcome};
use crate::repository::BrainRepositories;

const PAGE: i64 = 100;
const DEFAULT_MAX_EVENTS: u64 = 500;
const BUDGET_SHARE: u64 = 8;

/// The events a replay may read.
///
/// Proposals and the brain declarations they change are installation-wide,
/// so every proposal owns exactly the installation's brain consumer stream;
/// the outbox read is filtered to that consumer and an event addressed to
/// any other consumer is never read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayScope {
    Installation,
}

impl ReplayScope {
    #[must_use]
    pub const fn of(body: &ProposalBody) -> Self {
        match body {
            ProposalBody::Bloat(_)
            | ProposalBody::Relevance(_)
            | ProposalBody::Coverage(_)
            | ProposalBody::Extension { .. } => Self::Installation,
        }
    }

    #[must_use]
    pub const fn consumer(self) -> &'static str {
        match self {
            Self::Installation => BRAIN_CONSUMER,
        }
    }
}

/// One dry run's inputs.
///
/// The window and scope it reads, the declarations it runs on, the version
/// it reports and an optional event cap below the service's own.
#[derive(Debug, Clone)]
pub struct DryRun {
    pub window: AnalysisWindow,
    pub scope: ReplayScope,
    pub docs: BrainDocs,
    pub synonyms: SynonymsDoc,
    pub version: PipelineVersion,
    pub event_cap: Option<u64>,
}

/// Dry-runs the pipeline over past events; owns nothing it writes.
#[derive(Debug, Clone)]
pub struct ReplayService {
    repos: Arc<BrainRepositories>,
    outbox: OutboxConsumer,
    seams: PipelineSeams,
    profile: BrainProfile,
    max_events: u64,
}

impl ReplayService {
    #[must_use]
    pub const fn new(
        repos: Arc<BrainRepositories>,
        outbox: OutboxConsumer,
        seams: PipelineSeams,
        profile: BrainProfile,
    ) -> Self {
        Self {
            repos,
            outbox,
            seams,
            profile,
            max_events: DEFAULT_MAX_EVENTS,
        }
    }

    #[must_use]
    pub const fn with_max_events(mut self, max_events: u64) -> Self {
        self.max_events = max_events;
        self
    }

    pub async fn dry_run(
        &self,
        run: DryRun,
        model: Arc<dyn BrainModelClient>,
    ) -> BrainResult<ReplayReport> {
        let DryRun {
            window,
            scope,
            docs,
            synonyms,
            version,
            event_cap,
        } = run;
        let max_events = event_cap.map_or(self.max_events, |cap| cap.min(self.max_events));
        let reservation = reserve_budget(
            self.repos.write_pool(),
            &self.profile,
            BUDGET_SHARE,
            &version,
        )
        .await?;
        let counting = Arc::new(CountingModel::new(model, reservation.budget));
        let client: Arc<dyn BrainModelClient> = Arc::<CountingModel>::clone(&counting);
        let pipeline =
            BrainPipeline::builder(Arc::clone(&self.repos), client, self.profile.clone())
                .seams(self.seams.clone())
                .build();
        let mut progress = Progress {
            report: ReplayReport::new(version.clone()),
            landed: BTreeSet::new(),
        };
        let mut tx = self.repos.write_pool().begin().await?;
        let ctx = BatchContext::from_docs(docs, version, Utc::now()).with_synonyms(synonyms);
        let run = Run {
            pipeline: &pipeline,
            ctx: &ctx,
            counting: &counting,
            scope,
            max_events,
        };
        let replayed = self
            .replay_pages(&run, &mut tx, window, &mut progress)
            .await;
        let Progress { mut report, landed } = progress;
        let landed: Vec<BrainFactId> = landed.into_iter().collect();
        let written = match replayed {
            Ok(()) => ReplayRepository::facts_in_transaction(&mut tx, &landed).await,
            Err(error) => {
                let rolled_back = tx.rollback().await;
                settle_spend(self.repos.write_pool(), &reservation, &counting).await?;
                rolled_back?;
                return Err(error);
            },
        };
        let rolled_back = tx.rollback().await;
        settle_spend(self.repos.write_pool(), &reservation, &counting).await?;
        rolled_back?;
        let written = written?;
        let stored = ReplayRepository::stored(self.repos.read_pool(), &written).await?;
        diff::tally(&mut report, &written, &stored);
        report.tokens = counting.spent();
        Ok(report)
    }

    async fn replay_pages(
        &self,
        run: &Run<'_>,
        conn: &mut PgConnection,
        window: AnalysisWindow,
        progress: &mut Progress,
    ) -> BrainResult<()> {
        let mut page = OutboxReplayWindow {
            since: window.since,
            until: window.until,
            limit: PAGE,
            after: None,
        };
        loop {
            let items = self
                .outbox
                .replay_window(run.scope.consumer(), &page)
                .await?;
            let Some(last) = items.last() else {
                return Ok(());
            };
            page.after = Some(last.id.clone());
            for item in &items {
                if progress.report.events >= run.max_events || run.counting.exhausted() {
                    progress.report.truncated = true;
                    return Ok(());
                }
                run.one(conn, item, progress).await?;
            }
        }
    }
}

struct Progress {
    report: ReplayReport,
    landed: BTreeSet<BrainFactId>,
}

struct Run<'a> {
    pipeline: &'a BrainPipeline,
    ctx: &'a BatchContext,
    counting: &'a CountingModel,
    scope: ReplayScope,
    max_events: u64,
}

impl Run<'_> {
    async fn one(
        &self,
        conn: &mut PgConnection,
        item: &ReplayItem,
        progress: &mut Progress,
    ) -> BrainResult<()> {
        let Some(event) = decode(item) else {
            progress.report.undecodable += 1;
            return Ok(());
        };
        progress.report.events += 1;
        ReplayRepository::forget_result(&mut *conn, &item.id, self.ctx.version()).await?;
        let mut savepoint = conn.begin().await?;
        match self
            .pipeline
            .process(&item.id, event, &mut savepoint, self.ctx)
            .await
        {
            Ok(outcome) => {
                savepoint.commit().await?;
                if let ProcessOutcome::Finished(summary) = outcome {
                    progress.landed.extend(summary.facts);
                }
            },
            Err(error) => {
                progress.report.failed += 1;
                tracing::debug!(outbox_id = %item.id, error = %error, "Brain replay event failed");
                savepoint.rollback().await?;
            },
        }
        Ok(())
    }
}

fn decode(item: &ReplayItem) -> Option<BrainEvent> {
    if item.fact.version != BRAIN_EVENT_VERSION {
        return None;
    }
    // JSON: the fact data is the versioned brain event.
    serde_json::from_value(item.fact.data.clone()).ok()
}

/// A replay service with the model client its dry runs call.
#[derive(Clone)]
pub struct ProposalReplay {
    pub service: Arc<ReplayService>,
    pub model: Arc<dyn BrainModelClient>,
}

impl std::fmt::Debug for ProposalReplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProposalReplay")
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}
