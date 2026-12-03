//! The hybrid search: two arms inside the reader's access, fused, collapsed,
//! cut into snippets.
//!
//! A search with an empty scope returns nothing without touching the store.
//! Otherwise the text arm always runs; the vector arm runs when an embedder is
//! configured, the instance has pgvector and the query embeds. Whichever arm is
//! missing, [`SearchMode`] says so and why, typed, so a client can show that
//! results are keyword only. The arms are fused by Reciprocal Rank Fusion,
//! collapsed to one passage per document and near-duplicates dropped
//! ([`super::dedup`]), each kept passage gets its snippet, and a configured
//! [`Reranker`] reorders them, failing open to the fused order.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::dedup::dedup;
use super::fusion::fuse;
use super::scope::ReaderScope;
use super::snippet::{Snippet, snippet};
use super::store::{ARM_CANDIDATES, KnowledgeSearchFilters, Passage, SearchStore, VectorQuery};
use crate::answer::rerank::{RerankBreaker, Reranker, rerank_hits};
use crate::ingest::embed::{EmbedFailure, Embedder, vector_literal};
use crate::ingest::store::{IndexStoreError, VectorSupport};

pub const DEFAULT_LIMIT: usize = 10;
pub const MAX_LIMIT: usize = 50;

/// Why a search ran on text alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", content = "detail", rename_all = "snake_case")]
pub enum TextOnlyReason {
    NoEmbedder,
    VectorsUnavailable,
    EmbeddingFailed(String),
}

/// Which arms a search ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum SearchMode {
    Hybrid,
    TextOnly { why: TextOnlyReason },
}

/// One search, as asked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KnowledgeSearchRequest {
    pub query: String,
    pub filters: KnowledgeSearchFilters,
    pub prefer_lang: Option<String>,
    pub limit: Option<usize>,
}

/// One result: a passage, its fused score and its snippet.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub passage: Passage,
    pub score: f64,
    pub snippet: Snippet,
}

/// The results of a search and the arms that made them.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchOutcome {
    pub hits: Vec<Hit>,
    pub mode: SearchMode,
}

/// Why a search failed.
#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    #[error("the query is empty")]
    EmptyQuery,
    #[error(transparent)]
    Store(#[from] IndexStoreError),
}

/// Runs searches over a store and an optional embedder.
#[derive(Clone)]
pub struct Searcher {
    store: Arc<dyn SearchStore>,
    embedder: Option<Arc<dyn Embedder>>,
    reranker: Option<Arc<dyn Reranker>>,
    breaker: Arc<RerankBreaker>,
}

impl std::fmt::Debug for Searcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Searcher")
            .field("embedder", &self.embedder.as_ref().map(|e| e.fingerprint()))
            .finish_non_exhaustive()
    }
}

impl Searcher {
    pub fn new(store: Arc<dyn SearchStore>, embedder: Option<Arc<dyn Embedder>>) -> Self {
        Self {
            store,
            embedder,
            reranker: None,
            breaker: Arc::new(RerankBreaker::default()),
        }
    }

    #[must_use]
    pub fn with_reranker(mut self, reranker: Arc<dyn Reranker>) -> Self {
        self.reranker = Some(reranker);
        self
    }

    pub const fn has_embedder(&self) -> bool {
        self.embedder.is_some()
    }

    pub async fn search(
        &self,
        scope: &ReaderScope,
        request: &KnowledgeSearchRequest,
    ) -> Result<SearchOutcome, SearchError> {
        let query = request.query.trim();
        if query.is_empty() {
            return Err(SearchError::EmptyQuery);
        }
        let scope = scope.narrowed(&request.filters.spaces);
        if scope.is_empty() {
            return Ok(SearchOutcome {
                hits: Vec::new(),
                mode: self.idle_mode(),
            });
        }
        let filters = &request.filters;
        let text = self
            .store
            .text_arm(&scope, filters, query, ARM_CANDIDATES)
            .await?;
        let (vector, mode) = self.vector_arm(&scope, filters, query).await?;
        let fused = fuse(&vector, &text);
        let ids: Vec<_> = fused.iter().map(|(id, _)| id.clone()).collect();
        let passages = self.store.passages(&ids).await?;
        let hits = fused
            .into_iter()
            .filter_map(|(id, score)| {
                let passage = passages.iter().find(|p| p.chunk == id)?.clone();
                let shown = snippet(&passage.content, query);
                Some(Hit {
                    passage,
                    score,
                    snippet: shown,
                })
            })
            .collect();
        let limit = request.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
        let kept = dedup(hits, request.prefer_lang.as_deref());
        let (mut kept, scoring) =
            rerank_hits(self.reranker.as_deref(), &self.breaker, query, kept).await;
        tracing::debug!(?scoring, "knowledge search scored");
        kept.truncate(limit);
        Ok(SearchOutcome { hits: kept, mode })
    }

    fn idle_mode(&self) -> SearchMode {
        if self.embedder.is_some() {
            SearchMode::Hybrid
        } else {
            SearchMode::TextOnly {
                why: TextOnlyReason::NoEmbedder,
            }
        }
    }

    async fn vector_arm(
        &self,
        scope: &ReaderScope,
        filters: &KnowledgeSearchFilters,
        query: &str,
    ) -> Result<(Vec<systemprompt_identifiers::KnowledgeChunkId>, SearchMode), SearchError> {
        let text_only = |why| Ok((Vec::new(), SearchMode::TextOnly { why }));
        let Some(embedder) = &self.embedder else {
            return text_only(TextOnlyReason::NoEmbedder);
        };
        if self.store.vector_support().await? == VectorSupport::Unavailable {
            return text_only(TextOnlyReason::VectorsUnavailable);
        }
        let reply = embedder.embed(&[query.to_owned()]).await;
        let vector = match reply.map(|mut done| done.vectors.pop()) {
            Ok(Some(vector)) => vector,
            Ok(None) => return text_only(TextOnlyReason::EmbeddingFailed("no vector".to_owned())),
            Err(failure) => return text_only(reason_of(&failure)),
        };
        let fingerprint = embedder.fingerprint();
        let literal = vector_literal(&vector);
        let asked = VectorQuery {
            fingerprint: &fingerprint,
            vector: &literal,
        };
        let ids = self
            .store
            .vector_arm(scope, filters, &asked, ARM_CANDIDATES)
            .await?;
        Ok((ids, SearchMode::Hybrid))
    }
}

fn reason_of(failure: &EmbedFailure) -> TextOnlyReason {
    TextOnlyReason::EmbeddingFailed(failure.to_string())
}
