//! What the indexer reads and writes, as a port the knowledge repository
//! implements.
//!
//! The index is kept per variant: a document has one body per language, and
//! each is cut with its own language's text-search configuration, so every
//! call names a [`KnowledgeVariantKey`]. Writing a variant queues it; the
//! indexer claims a batch of queued variants, reads each one, re-cuts it and
//! applies the plan, then embeds the chunks that have no vector for the
//! current fingerprint and records what each billed request cost. Between the
//! two it writes the synopses the context strategy waits for
//! ([`SynopsisTask`], [`SynopsisWrite`]); a store without synopses keeps the
//! defaults, under which nothing waits. [`VectorSupport`] says whether
//! the instance has pgvector: without it the chunks are still cut and searched
//! by text, and nothing is embedded. The port is used as `&dyn`/`Arc<dyn>` so
//! the job is written once over any store, hence `#[async_trait]`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use systemprompt_identifiers::{ContentHash, KnowledgeChunkId, KnowledgeDocumentId};

use super::bisect::{Spend, Vectored};
use super::reindex::{ReindexPlan, StoredChunk};

/// Whether the vector column and its index exist on this instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorSupport {
    Available,
    Unavailable,
}

/// One language of one document: the unit the index is kept in.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KnowledgeVariantKey {
    pub document: KnowledgeDocumentId,
    pub lang: String,
}

impl KnowledgeVariantKey {
    #[must_use]
    pub fn new(document: KnowledgeDocumentId, lang: impl Into<String>) -> Self {
        Self {
            document,
            lang: lang.into(),
        }
    }
}

/// A variant as the indexer reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexSource {
    pub title: String,
    pub description: String,
    pub body: String,
    pub content_hash: ContentHash,
    pub indexed_hash: Option<ContentHash>,
    pub eligible: bool,
}

/// A chunk waiting for its vector, with the document context its prefix is made
/// from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbedTask {
    pub id: KnowledgeChunkId,
    pub title: String,
    pub description: String,
    pub heading_path: String,
    pub synopsis: Option<String>,
    pub content: String,
    pub content_hash: ContentHash,
}

/// A chunk waiting for its synopsis, with the language and body of its variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynopsisTask {
    pub id: KnowledgeChunkId,
    pub lang: String,
    pub content: String,
    pub content_hash: ContentHash,
    pub body: String,
}

/// A synopsis to store, bound to the chunk text it describes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynopsisWrite {
    pub id: KnowledgeChunkId,
    pub text: String,
    pub content_hash: ContentHash,
}

/// Which chunks wait for their synopsis before they are embedded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SynopsisWait {
    #[default]
    Nothing,
    Headingless,
    Every,
}

/// Why the index store failed.
#[derive(Debug, thiserror::Error)]
#[error("the knowledge index store failed: {0}")]
pub struct IndexStoreError(#[source] pub Box<dyn std::error::Error + Send + Sync>);

/// The index's view of the knowledge repository; held as `dyn` by the job,
/// hence `#[async_trait]`.
#[async_trait]
pub trait IndexStore: Send + Sync {
    async fn vector_support(&self) -> Result<VectorSupport, IndexStoreError>;

    async fn claim_queued(&self, limit: i64) -> Result<Vec<KnowledgeVariantKey>, IndexStoreError>;

    async fn source(
        &self,
        variant: &KnowledgeVariantKey,
    ) -> Result<Option<IndexSource>, IndexStoreError>;

    async fn stored_chunks(
        &self,
        variant: &KnowledgeVariantKey,
    ) -> Result<Vec<StoredChunk>, IndexStoreError>;

    async fn apply(
        &self,
        variant: &KnowledgeVariantKey,
        content_hash: &ContentHash,
        plan: &ReindexPlan,
    ) -> Result<(), IndexStoreError>;

    async fn purge(&self, variant: &KnowledgeVariantKey) -> Result<(), IndexStoreError>;

    async fn settle(&self, variant: &KnowledgeVariantKey) -> Result<(), IndexStoreError>;

    async fn unembedded(
        &self,
        fingerprint: &str,
        limit: i64,
    ) -> Result<Vec<EmbedTask>, IndexStoreError>;

    async fn store_vectors(
        &self,
        fingerprint: &str,
        vectors: &[Vectored],
    ) -> Result<(), IndexStoreError>;

    async fn mark_rejected(&self, chunks: &[KnowledgeChunkId]) -> Result<(), IndexStoreError>;

    async fn record_spends(
        &self,
        fingerprint: &str,
        spends: &[Spend],
    ) -> Result<(), IndexStoreError>;

    async fn unembedded_after(
        &self,
        fingerprint: &str,
        limit: i64,
        _wait: SynopsisWait,
    ) -> Result<Vec<EmbedTask>, IndexStoreError> {
        self.unembedded(fingerprint, limit).await
    }

    async fn synopsis_tasks(
        &self,
        _limit: i64,
        _every: bool,
    ) -> Result<Vec<SynopsisTask>, IndexStoreError> {
        Ok(Vec::new())
    }

    async fn store_synopses(&self, _writes: &[SynopsisWrite]) -> Result<u64, IndexStoreError> {
        Ok(0)
    }

    async fn mark_synopsis_errors(
        &self,
        _chunks: &[KnowledgeChunkId],
    ) -> Result<(), IndexStoreError> {
        Ok(())
    }
}
