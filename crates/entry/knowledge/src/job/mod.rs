//! The server assembly of the knowledge base: its AI seams, the index job's
//! indexer and the `knowledge` toolset.
//!
//! [`contribute`] is called by the `knowledge-http` member. After governance it
//! provides [`KnowledgeSeams`] (the inference provider, the embedder of the
//! configured model, the reranker and the link key, each optional, and the
//! context strategy; see [`keys`]), the `KnowledgeStoreBackend` the routes
//! and tools call, and the domain's `Indexer` over the repository, that
//! embedder and the seams' synopses, which the `knowledge_index` job of the
//! `knowledge` member reads from its dependencies. The embedder needs core's
//! `AiService`, which the `ai` member provides sealed after governance; on an
//! instance with no inference configured it is withheld, the indexer only
//! cuts documents and search runs as text only. A run writes the synopses its
//! strategy waits for as the job's owner. Answers are written per
//! asker through the seams, as that user. Core's AI service
//! has no rerank call, so the reranker is `UnavailableReranker`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod keys;

use std::sync::Arc;

use systemprompt_ai::AiService;
use systemprompt_database::DbPool;
use systemprompt_extension::prelude::*;
use systemprompt_identifiers::UserId;
use systemprompt_knowledge::KnowledgeRepository;
use systemprompt_knowledge::answer::rerank::{Reranker, UnavailableReranker};
use systemprompt_knowledge::answer::service::{AnswerWriter, AnswerWriters};
use systemprompt_knowledge::answer::synopsis::{ContextStrategy, Summarizer, Summarizers};
use systemprompt_knowledge::assets::limits::AssetLimits;
use systemprompt_knowledge::assets::service::AssetService;
use systemprompt_knowledge::ingest::embed::Embedder;
use systemprompt_knowledge::ingest::indexer::Indexer;
use systemprompt_knowledge::search::service::Searcher;
use systemprompt_mcp_host::contract::ToolsetSlot;
use systemprompt_models::ai::DynAiProvider;
use systemprompt_traits::storage::FileStorage;
use systemprompt_users::UserRepository;

use crate::ai::{AiAnswerWriter, AiEmbedder, AiSummarizer};
use crate::backend::{DynKnowledgeBackend, KnowledgeStoreBackend};
use crate::mcp::links::KnowledgeLinks;

/// The models and keys the knowledge services are built over, each optional.
#[derive(Clone)]
pub struct KnowledgeSeams {
    ai: Option<DynAiProvider>,
    embedder: Option<Arc<dyn Embedder>>,
    reranker: Arc<dyn Reranker>,
    links: Option<KnowledgeLinks>,
    strategy: ContextStrategy,
}

impl std::fmt::Debug for KnowledgeSeams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KnowledgeSeams")
            .field("ai", &self.ai.is_some())
            .field("embedder", &self.embedder.as_ref().map(|e| e.fingerprint()))
            .field("reranker", &self.reranker)
            .field("links", &self.links)
            .field("strategy", &self.strategy)
            .finish()
    }
}

impl KnowledgeSeams {
    pub fn new(ai: Option<DynAiProvider>, embedder: Option<Arc<dyn Embedder>>) -> Self {
        Self {
            ai,
            embedder,
            reranker: Arc::new(UnavailableReranker),
            links: None,
            strategy: ContextStrategy::default(),
        }
    }

    #[must_use]
    pub const fn with_strategy(mut self, strategy: ContextStrategy) -> Self {
        self.strategy = strategy;
        self
    }

    pub const fn strategy(&self) -> ContextStrategy {
        self.strategy
    }

    #[must_use]
    pub fn with_reranker(mut self, reranker: Arc<dyn Reranker>) -> Self {
        self.reranker = reranker;
        self
    }

    #[must_use]
    pub fn with_links(mut self, links: KnowledgeLinks) -> Self {
        self.links = Some(links);
        self
    }

    pub fn embedder(&self) -> Option<Arc<dyn Embedder>> {
        self.embedder.clone()
    }

    pub fn reranker(&self) -> Arc<dyn Reranker> {
        Arc::clone(&self.reranker)
    }

    pub const fn links(&self) -> Option<&KnowledgeLinks> {
        self.links.as_ref()
    }

    pub fn answer_writer(&self, asker: &UserId) -> Option<Arc<dyn AnswerWriter>> {
        self.ai.as_ref().map(|ai| -> Arc<dyn AnswerWriter> {
            Arc::new(AiAnswerWriter::new(Arc::clone(ai), asker.clone()))
        })
    }

    pub fn summarizer(&self, owner: &UserId) -> Option<Arc<dyn Summarizer>> {
        self.ai.as_ref().map(|ai| -> Arc<dyn Summarizer> {
            Arc::new(AiSummarizer::new(Arc::clone(ai), owner.clone()))
        })
    }
}

impl AnswerWriters for KnowledgeSeams {
    fn writer_for(&self, asker: &UserId) -> Option<Arc<dyn AnswerWriter>> {
        self.answer_writer(asker)
    }
}

impl Summarizers for KnowledgeSeams {
    fn summarizer_for(&self, owner: &UserId) -> Option<Arc<dyn Summarizer>> {
        self.summarizer(owner)
    }
}

pub fn contribute(c: &mut Contributions<'_>) {
    c.provide_after_governance(seams)
        .provide_after_governance(links)
        .provide_after_governance(indexer)
        .provide_after_governance(backend);
    crate::mcp::toolset::contribute(c.slot::<ToolsetSlot>());
    crate::http::signed::contribute(c);
}

fn seams(r: &Resolved<'_>) -> Result<KnowledgeSeams, ProvideError> {
    let config = keys::index_config(r)?;
    let ai = r.optional::<DynAiProvider>();
    let embedder = r
        .optional::<Arc<AiService>>()
        .map(|service| -> Arc<dyn Embedder> {
            Arc::new(AiEmbedder::configured(service, &config.embedding))
        });
    let seams = KnowledgeSeams::new(ai, embedder).with_strategy(config.context);
    Ok(match keys::link_signer(r) {
        Some(links) => seams.with_links(links),
        None => seams,
    })
}

fn links(r: &Resolved<'_>) -> Result<KnowledgeLinks, ProvideError> {
    r.get::<KnowledgeSeams>()?
        .links()
        .cloned()
        .ok_or(ProvideError::Withheld)
}

fn indexer(r: &Resolved<'_>) -> Result<Indexer, ProvideError> {
    let db = r.get::<DbPool>()?;
    let seams = r.get::<KnowledgeSeams>()?;
    let strategy = seams.strategy();
    let embedder = seams.embedder();
    Ok(
        Indexer::new(Arc::new(KnowledgeRepository::new(&db)), embedder)
            .with_synopses(Arc::new(seams), strategy),
    )
}

fn backend(r: &Resolved<'_>) -> Result<DynKnowledgeBackend, ProvideError> {
    let db = r.get::<DbPool>()?;
    let seams = r.get::<KnowledgeSeams>()?;
    let storage = r.get::<Arc<dyn FileStorage>>()?;
    let repo = KnowledgeRepository::new(&db);
    let searcher =
        Searcher::new(Arc::new(repo.clone()), seams.embedder()).with_reranker(seams.reranker());
    let assets = AssetService::new(Arc::new(repo.clone()), storage, AssetLimits::default());
    let users = UserRepository::new(&db);
    let answers: Arc<dyn AnswerWriters> = Arc::new(seams);
    Ok(Arc::new(KnowledgeStoreBackend::new(
        repo,
        searcher,
        Some(answers),
        assets,
        users,
    )))
}
