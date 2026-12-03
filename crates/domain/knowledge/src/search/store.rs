//! What the search reads, as a port the knowledge repository implements.
//!
//! Both arms take the reader's scope and the filters inside their SQL and
//! return chunk ids best first: the vector arm by cosine distance over the
//! HNSW index of the current fingerprint, the text arm by `ts_rank` of
//! `websearch_to_tsquery` in each chunk's language. The passages are then read
//! once, by id. Held as `dyn` by the searcher and the answer, hence
//! `#[async_trait]`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use systemprompt_identifiers::{KnowledgeChunkId, KnowledgeDocumentId, KnowledgeSpaceId};

use super::filter::PropertyFilter;
use super::scope::ReaderScope;
use crate::ingest::store::{IndexStoreError, VectorSupport};

pub const ARM_CANDIDATES: i64 = 100;

/// One chunk of a document as a result shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Passage {
    pub chunk: KnowledgeChunkId,
    pub document: KnowledgeDocumentId,
    pub space: KnowledgeSpaceId,
    pub title: String,
    pub heading_path: String,
    pub lang: String,
    pub sequence: i32,
    pub content: String,
}

/// A query vector, as Postgres reads it, and the fingerprint of the model that
/// made it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VectorQuery<'a> {
    pub fingerprint: &'a str,
    pub vector: &'a str,
}

/// What narrows a search besides access.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KnowledgeSearchFilters {
    pub spaces: Vec<KnowledgeSpaceId>,
    pub under: Option<KnowledgeDocumentId>,
    pub lang: Option<String>,
    pub properties: PropertyFilter,
}

/// The search's view of the knowledge repository; held as `dyn`, hence
/// `#[async_trait]`.
#[async_trait]
pub trait SearchStore: Send + Sync {
    async fn vector_support(&self) -> Result<VectorSupport, IndexStoreError>;

    async fn vector_arm(
        &self,
        scope: &ReaderScope,
        filters: &KnowledgeSearchFilters,
        query: &VectorQuery<'_>,
        limit: i64,
    ) -> Result<Vec<KnowledgeChunkId>, IndexStoreError>;

    async fn text_arm(
        &self,
        scope: &ReaderScope,
        filters: &KnowledgeSearchFilters,
        query: &str,
        limit: i64,
    ) -> Result<Vec<KnowledgeChunkId>, IndexStoreError>;

    async fn passages(&self, chunks: &[KnowledgeChunkId]) -> Result<Vec<Passage>, IndexStoreError>;
}
