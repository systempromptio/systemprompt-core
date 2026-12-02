//! What the indexer reads and writes, as a port the knowledge repository implements.
//!
//! Writing a document queues it; the indexer claims a batch of queued documents,
//! reads each one, re-cuts it and applies the plan, then embeds the chunks that
//! have no vector for the current fingerprint. [`VectorSupport`] says whether
//! the instance has pgvector: without it the chunks are still cut and searched
//! by text, and nothing is embedded. The port is used as `&dyn`/`Arc<dyn>` so
//! the job is written once over any store, hence `#[async_trait]`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use systemprompt_identifiers::{ContentHash, KnowledgeChunkId, KnowledgeDocumentId};

use super::bisect::Vectored;
use super::reindex::{ReindexPlan, StoredChunk};

/// Whether the vector column and its index exist on this instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorSupport {
    Available,
    Unavailable,
}

/// A document as the indexer reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexSource {
    pub title: String,
    pub description: String,
    pub body: String,
    pub content_hash: ContentHash,
    pub indexed_hash: Option<ContentHash>,
    pub eligible: bool,
}

/// A chunk waiting for its vector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbedTask {
    pub id: KnowledgeChunkId,
    pub title: String,
    pub heading_path: String,
    pub content: String,
    pub content_hash: ContentHash,
}

/// Why the index store failed.
#[derive(Debug, thiserror::Error)]
#[error("the knowledge index store failed: {0}")]
pub struct IndexStoreError(#[source] pub Box<dyn std::error::Error + Send + Sync>);

/// The index's view of the knowledge repository; held as `dyn` by the job, hence `#[async_trait]`.
#[async_trait]
pub trait IndexStore: Send + Sync {
    async fn vector_support(&self) -> Result<VectorSupport, IndexStoreError>;

    async fn claim_queued(&self, limit: i64) -> Result<Vec<KnowledgeDocumentId>, IndexStoreError>;

    async fn source(
        &self,
        document: &KnowledgeDocumentId,
    ) -> Result<Option<IndexSource>, IndexStoreError>;

    async fn stored_chunks(
        &self,
        document: &KnowledgeDocumentId,
    ) -> Result<Vec<StoredChunk>, IndexStoreError>;

    async fn apply(
        &self,
        document: &KnowledgeDocumentId,
        content_hash: &ContentHash,
        plan: &ReindexPlan,
    ) -> Result<(), IndexStoreError>;

    async fn purge(&self, document: &KnowledgeDocumentId) -> Result<(), IndexStoreError>;

    async fn settle(&self, document: &KnowledgeDocumentId) -> Result<(), IndexStoreError>;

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
}
