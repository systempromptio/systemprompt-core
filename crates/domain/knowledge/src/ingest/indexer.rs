//! The indexer: one run works the queue, writes the synopses chunks wait for,
//! then embeds what has no vector yet.
//!
//! A run is safe to repeat and to interrupt. A queued variant is purged when
//! it is gone or not eligible, skipped when its hash is the one it was indexed
//! at, and otherwise re-cut and planned against its stored chunks, so only new
//! text is embedded again. A run made as its owner ([`Indexer::run_as`]) asks
//! the owner's synopsis model for the chunks the context strategy situates by
//! synopsis ([`super::synopses`]). Embedding runs only where the store has
//! pgvector and an embedder is configured, in batches that bisect around a
//! refused text, each chunk prefixed with its document context as dynbrain
//! does ([`crate::answer::synopsis::prefix`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_identifiers::{ContentHash, UserId};

use super::bisect::{EmbedCandidate, embed_bisecting};
use super::chunker::chunk_document;
use super::embed::Embedder;
use super::hash::sha256_hex;
use super::reindex::plan;
use super::store::{
    EmbedTask, IndexStore, IndexStoreError, KnowledgeVariantKey, SynopsisWait, VectorSupport,
};
use crate::answer::synopsis::{
    ChunkContext, ContextStrategy, Summarizers, document_context, embedding_text, prefix,
};
use crate::assets::markdown::index_text;

pub const QUEUE_BATCH: i64 = 50;
pub const EMBED_BATCH: i64 = 50;

/// What one run did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexReport {
    pub indexed: usize,
    pub unchanged: usize,
    pub purged: usize,
    pub embedded: usize,
    pub rejected: usize,
    pub synopses: usize,
    pub synopsis_errors: usize,
    pub synopses_waiting: usize,
    pub vectors: Option<VectorSupport>,
    pub stopped: Option<String>,
}

impl IndexReport {
    pub fn summary(&self) -> String {
        let vectors = match self.vectors {
            Some(VectorSupport::Available) => "available",
            Some(VectorSupport::Unavailable) => "unavailable",
            None => "not configured",
        };
        format!(
            "indexed {}, unchanged {}, purged {}, synopses {} ({} refused, {} waiting), embedded {}, rejected {}, vectors {vectors}",
            self.indexed,
            self.unchanged,
            self.purged,
            self.synopses,
            self.synopsis_errors,
            self.synopses_waiting,
            self.embedded,
            self.rejected
        )
    }
}

/// Works the index queue over a store, an optional embedder and optional
/// synopses.
#[derive(Clone)]
pub struct Indexer {
    pub(super) store: Arc<dyn IndexStore>,
    embedder: Option<Arc<dyn Embedder>>,
    pub(super) summarizers: Option<Arc<dyn Summarizers>>,
    pub(super) strategy: ContextStrategy,
}

impl std::fmt::Debug for Indexer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Indexer")
            .field("embedder", &self.embedder.as_ref().map(|e| e.fingerprint()))
            .field("synopses", &self.summarizers.is_some())
            .field("strategy", &self.strategy)
            .finish_non_exhaustive()
    }
}

impl Indexer {
    pub fn new(store: Arc<dyn IndexStore>, embedder: Option<Arc<dyn Embedder>>) -> Self {
        Self {
            store,
            embedder,
            summarizers: None,
            strategy: ContextStrategy::default(),
        }
    }

    #[must_use]
    pub fn with_synopses(
        mut self,
        summarizers: Arc<dyn Summarizers>,
        strategy: ContextStrategy,
    ) -> Self {
        self.summarizers = Some(summarizers);
        self.strategy = strategy;
        self
    }

    pub async fn run(&self) -> Result<IndexReport, IndexStoreError> {
        self.run_for(None).await
    }

    pub async fn run_as(&self, owner: &UserId) -> Result<IndexReport, IndexStoreError> {
        self.run_for(Some(owner)).await
    }

    async fn run_for(&self, owner: Option<&UserId>) -> Result<IndexReport, IndexStoreError> {
        let mut report = IndexReport::default();
        loop {
            let queued = self.store.claim_queued(QUEUE_BATCH).await?;
            if queued.is_empty() {
                break;
            }
            for variant in &queued {
                self.index_one(variant, &mut report).await?;
            }
        }
        let wait = self.write_synopses(owner, &mut report).await?;
        let Some(embedder) = self.embedder.clone() else {
            return Ok(report);
        };
        let support = self.store.vector_support().await?;
        report.vectors = Some(support);
        if support == VectorSupport::Available {
            self.embed_pending(embedder.as_ref(), wait, &mut report)
                .await?;
        }
        Ok(report)
    }

    async fn index_one(
        &self,
        variant: &KnowledgeVariantKey,
        report: &mut IndexReport,
    ) -> Result<(), IndexStoreError> {
        let source = self.store.source(variant).await?;
        match source {
            Some(source) if source.eligible => {
                if source.indexed_hash.as_ref() == Some(&source.content_hash) {
                    report.unchanged += 1;
                } else {
                    let chunks = chunk_document(&index_text(&source.body));
                    let stored = self.store.stored_chunks(variant).await?;
                    let reindex = plan(&stored, &chunks);
                    self.store
                        .apply(variant, &source.content_hash, &reindex)
                        .await?;
                    report.indexed += 1;
                }
            },
            _ => {
                self.store.purge(variant).await?;
                report.purged += 1;
            },
        }
        self.store.settle(variant).await
    }

    async fn embed_pending(
        &self,
        embedder: &dyn Embedder,
        wait: SynopsisWait,
        report: &mut IndexReport,
    ) -> Result<(), IndexStoreError> {
        let fingerprint = embedder.fingerprint();
        loop {
            let tasks = self
                .store
                .unembedded_after(&fingerprint, EMBED_BATCH, wait)
                .await?;
            if tasks.is_empty() {
                return Ok(());
            }
            let candidates: Vec<EmbedCandidate> =
                tasks.iter().map(|task| self.candidate(task)).collect();
            let run = embed_bisecting(embedder, &candidates).await;
            self.store.store_vectors(&fingerprint, &run.vectors).await?;
            self.store.mark_rejected(&run.rejected).await?;
            self.store.record_spends(&fingerprint, &run.spends).await?;
            report.embedded += run.vectors.len();
            report.rejected += run.rejected.len();
            if let Some(failure) = run.stopped {
                report.stopped = Some(failure.to_string());
                return Ok(());
            }
            if run.vectors.is_empty() && run.rejected.is_empty() {
                return Ok(());
            }
        }
    }

    fn candidate(&self, task: &EmbedTask) -> EmbedCandidate {
        let document = document_context(&task.title, &index_text(&task.description));
        let chunk = ChunkContext {
            content: &task.content,
            heading_path: &task.heading_path,
            synopsis: task.synopsis.as_deref(),
        };
        let lead = prefix(self.strategy, &document, &chunk);
        EmbedCandidate {
            id: task.id.clone(),
            text: embedding_text(&lead, &task.content),
            context_hash: ContentHash::new(sha256_hex(lead.as_bytes())),
        }
    }
}
