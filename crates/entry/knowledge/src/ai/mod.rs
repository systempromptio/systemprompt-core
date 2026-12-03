//! The knowledge base's models over core's AI service.
//!
//! [`AiEmbedder`] implements the domain's `Embedder` over `AiService::embed`
//! at 1536 dimensions, priced from the catalog; an embedding leaves no
//! `ai_requests` row, so the indexer records its cost. [`AiAnswerWriter`] and
//! [`AiSummarizer`] implement `AnswerWriter` and `Summarizer` over the
//! process's inference provider, so every answer and synopsis is routed,
//! governed and audited there as the user or job it is written for.
//! [`KnowledgeIndexConfig`] names the embedding model and the context
//! strategy from the services configuration.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod classify;
mod embedder;
mod model;
mod writer;

pub use classify::{answer_failure, embed_failure};
pub use embedder::{AiEmbedder, EMBEDDING_MODEL, EMBEDDING_PROVIDER};
pub use model::{
    CONFIG_DIR, CONFIG_FILE, KnowledgeConfigError, KnowledgeEmbeddingModel, KnowledgeIndexConfig,
};
pub use writer::{AiAnswerWriter, AiSummarizer, KNOWLEDGE_AGENT};
