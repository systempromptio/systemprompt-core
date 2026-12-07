//! Repositories over the brain tables, built once into
//! [`BrainRepositories`] and shared by the pipeline, services, recall and
//! jobs.
//!
//! A write the consumer runs inside its claimed outbox transaction, or the
//! config plane inside the host's apply transaction, takes the connection as
//! an argument; reads that join no transaction run on the repository's own
//! pools. [`FactRepository::apply`] is the only path that changes a stored
//! fact, and it writes the revision row on the same connection; the
//! derived indexes (`crate::index`) are refreshed on that connection too.
//! The one exception is [`UsageRepository::set_rates`], which sets the
//! derived usage columns without a revision.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod alias_owner;
mod dedupe_set;
mod dispute_listing;
mod disputes;
mod event_results;
mod extractions;
mod fact_apply;
mod fact_insert;
mod fact_lifecycle;
mod fact_listing;
mod facts;
mod failures;
mod graph_links;
mod kind_health;
mod links;
mod locks;
mod outcomes;
mod pipeline_versions;
mod plane;
mod plane_docs;
mod proposals;
mod recall_cells;
mod recall_listing;
mod recall_stats;
mod recalls;
mod retention;
mod revisions;
mod search_index;
mod search_terms;
mod source_stats;
mod subject_links;
mod subjects;
mod subscriptions;
mod synonyms;
mod tombstones;
mod usage;
mod working_set;

use std::sync::Arc;

use sqlx::PgPool;
use systemprompt_database::DbPool;

pub use alias_owner::ReleasedAlias;
pub use dedupe_set::DedupeSetRepository;
pub use dispute_listing::DisputeRow;
pub use disputes::DisputeRepository;
pub use event_results::{EventClaim, EventResultRepository};
pub use extractions::ExtractionRepository;
pub use facts::{FactCounts, FactRepository};
pub use failures::FailureRepository;
pub use kind_health::KindHealthRow;
pub use links::{FactLink, FactLinkRepository};
pub use locks::BrainLocks;
pub use outcomes::OutcomeRepository;
pub use pipeline_versions::PipelineVersionRepository;
pub use plane::{
    InterestRepository, KindRepository, PlaneWrite, TopicRepository, WorkflowRepository,
};
pub use plane_docs::ConfigDocRepository;
pub use proposals::{ProposalRepository, StoredProposal};
pub use recall_listing::{RecallReceiptRow, RecallTotals};
pub use recall_stats::STATS_ALL;
pub use recalls::RecallRepository;
pub use retention::RetentionRepository;
pub use revisions::FactRevisionRepository;
pub use search_index::SearchIndexRepository;
pub use search_terms::{SearchTerms, SearchTermsRepository};
pub use source_stats::{EventKindRuns, SourceKindCounts};
pub use subject_links::{SubjectLink, SubjectLinkRepository};
pub use subjects::{AliasMatch, AliasRepository, SubjectRepository};
pub use subscriptions::SubscriptionRepository;
pub use synonyms::{SYNONYMS_DOC_ID, SynonymsRepository};
pub use tombstones::TombstoneRepository;
pub use usage::{FactUsageRates, UsageCounts, UsageRepository};
pub use working_set::{WorkingSetCounts, WorkingSetRepository};

/// Every brain repository, constructed together from one pool.
#[derive(Debug, Clone)]
pub struct BrainRepositories {
    pub facts: Arc<FactRepository>,
    pub revisions: Arc<FactRevisionRepository>,
    pub kinds: Arc<KindRepository>,
    pub topics: Arc<TopicRepository>,
    pub interests: Arc<InterestRepository>,
    pub workflows: Arc<WorkflowRepository>,
    pub config_docs: Arc<ConfigDocRepository>,
    pub pipeline_versions: Arc<PipelineVersionRepository>,
    pub subjects: Arc<SubjectRepository>,
    pub aliases: Arc<AliasRepository>,
    pub extractions: Arc<ExtractionRepository>,
    pub event_results: Arc<EventResultRepository>,
    pub failures: Arc<FailureRepository>,
    pub disputes: Arc<DisputeRepository>,
    pub tombstones: Arc<TombstoneRepository>,
    pub recalls: Arc<RecallRepository>,
    pub outcomes: Arc<OutcomeRepository>,
    pub proposals: Arc<ProposalRepository>,
    pub retention: Arc<RetentionRepository>,
    pub usage: Arc<UsageRepository>,
    pub subscriptions: Arc<SubscriptionRepository>,
    pools: Pools,
}

impl BrainRepositories {
    pub fn new(db: &DbPool) -> Self {
        let pools = Pools::new(db);
        Self {
            facts: Arc::new(FactRepository::new(pools.clone())),
            revisions: Arc::new(FactRevisionRepository::new(pools.clone())),
            kinds: Arc::new(KindRepository::new(pools.clone())),
            topics: Arc::new(TopicRepository::new(pools.clone())),
            interests: Arc::new(InterestRepository::new(pools.clone())),
            workflows: Arc::new(WorkflowRepository::new(pools.clone())),
            config_docs: Arc::new(ConfigDocRepository::new(pools.clone())),
            pipeline_versions: Arc::new(PipelineVersionRepository::new(pools.clone())),
            subjects: Arc::new(SubjectRepository::new(pools.clone())),
            aliases: Arc::new(AliasRepository::new(pools.clone())),
            extractions: Arc::new(ExtractionRepository::new(pools.clone())),
            event_results: Arc::new(EventResultRepository::new(pools.clone())),
            failures: Arc::new(FailureRepository::new(pools.clone())),
            disputes: Arc::new(DisputeRepository::new(pools.clone())),
            tombstones: Arc::new(TombstoneRepository::new(pools.clone())),
            recalls: Arc::new(RecallRepository::new(pools.clone())),
            outcomes: Arc::new(OutcomeRepository::new(pools.clone())),
            proposals: Arc::new(ProposalRepository::new(pools.clone())),
            retention: Arc::new(RetentionRepository::new(pools.clone())),
            usage: Arc::new(UsageRepository::new(pools.clone())),
            subscriptions: Arc::new(SubscriptionRepository::new(pools.clone())),
            pools,
        }
    }

    #[must_use]
    pub fn read_pool(&self) -> &PgPool {
        &self.pools.read
    }

    #[must_use]
    pub fn write_pool(&self) -> &PgPool {
        &self.pools.write
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Pools {
    pub(crate) read: Arc<PgPool>,
    pub(crate) write: Arc<PgPool>,
}

impl Pools {
    fn new(db: &DbPool) -> Self {
        Self {
            read: db.pool(),
            write: db.write_pool(),
        }
    }
}
