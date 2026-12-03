//! [`AiEmbedder`]: the knowledge embeddings through `AiService::embed`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_ai::AiService;
use systemprompt_identifiers::ProviderId;
use systemprompt_knowledge::ingest::embed::{DIMENSIONS, EmbedFailure, Embedder, Embedding};
use systemprompt_models::ai::EmbeddingRequest;

use super::classify::embed_failure;

pub const EMBEDDING_PROVIDER: &str = "openai";
pub const EMBEDDING_MODEL: &str = "text-embedding-3-large";

/// Embeddings of one provider and model at the index's dimensions.
#[derive(Clone)]
pub struct AiEmbedder {
    ai: Arc<AiService>,
    provider: String,
    model: String,
}

impl std::fmt::Debug for AiEmbedder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiEmbedder")
            .field("provider", &self.provider)
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

impl AiEmbedder {
    pub fn new(ai: Arc<AiService>, provider: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            ai,
            provider: provider.into(),
            model: model.into(),
        }
    }

    pub fn openai(ai: Arc<AiService>) -> Self {
        Self::new(ai, EMBEDDING_PROVIDER, EMBEDDING_MODEL)
    }

    pub fn configured(ai: Arc<AiService>, model: &super::KnowledgeEmbeddingModel) -> Self {
        Self::new(ai, model.provider.as_str(), model.model.as_str())
    }
}

#[async_trait]
impl Embedder for AiEmbedder {
    fn fingerprint(&self) -> String {
        format!("{}:{}:{DIMENSIONS}", self.provider, self.model)
    }

    async fn embed(&self, texts: &[String]) -> Result<Embedding, EmbedFailure> {
        let request = EmbeddingRequest::new(self.model.as_str(), texts.to_vec())
            .with_dimensions(DIMENSIONS as u32)
            .with_provider(ProviderId::new(self.provider.as_str()));
        let done = self.ai.embed(&request).await.map_err(embed_failure)?;
        Ok(Embedding {
            vectors: done.response.vectors,
            input_tokens: done.response.usage.input_tokens,
            cost_microdollars: done.cost_microdollars,
        })
    }
}
