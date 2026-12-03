//! The indexer: one run works the queue, then embeds what has no vector yet.
//!
//! A run is safe to repeat and to interrupt. A queued variant is purged when
//! it is gone or not eligible, skipped when its hash is the one it was indexed
//! at, and otherwise re-cut and planned against its stored chunks, so only new
//! text is embedded again. Embedding runs only where the store has pgvector and
//! an embedder is configured, in batches that bisect around a refused text.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use super::bisect::{EmbedCandidate, embed_bisecting};
use super::chunker::chunk_document;
use super::embed::Embedder;
use super::hash::embedding_input;
use super::reindex::plan;
use super::store::{IndexStore, IndexStoreError, KnowledgeVariantKey, VectorSupport};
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
            "indexed {}, unchanged {}, purged {}, embedded {}, rejected {}, vectors {vectors}",
            self.indexed, self.unchanged, self.purged, self.embedded, self.rejected
        )
    }
}

/// Works the index queue over a store and an optional embedder.
#[derive(Clone)]
pub struct Indexer {
    store: Arc<dyn IndexStore>,
    embedder: Option<Arc<dyn Embedder>>,
}

impl std::fmt::Debug for Indexer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Indexer")
            .field("embedder", &self.embedder.as_ref().map(|e| e.fingerprint()))
            .finish_non_exhaustive()
    }
}

impl Indexer {
    pub fn new(store: Arc<dyn IndexStore>, embedder: Option<Arc<dyn Embedder>>) -> Self {
        Self { store, embedder }
    }

    pub async fn run(&self) -> Result<IndexReport, IndexStoreError> {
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
        let Some(embedder) = self.embedder.clone() else {
            return Ok(report);
        };
        let support = self.store.vector_support().await?;
        report.vectors = Some(support);
        if support == VectorSupport::Available {
            self.embed_pending(embedder.as_ref(), &mut report).await?;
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
        report: &mut IndexReport,
    ) -> Result<(), IndexStoreError> {
        let fingerprint = embedder.fingerprint();
        loop {
            let tasks = self.store.unembedded(&fingerprint, EMBED_BATCH).await?;
            if tasks.is_empty() {
                return Ok(());
            }
            let candidates: Vec<EmbedCandidate> = tasks
                .into_iter()
                .map(|task| EmbedCandidate {
                    id: task.id,
                    text: embedding_input(&task.title, &task.heading_path, &task.content),
                    context_hash: task.content_hash,
                })
                .collect();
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
}
