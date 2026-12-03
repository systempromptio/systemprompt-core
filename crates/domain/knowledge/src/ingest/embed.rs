//! What the indexer and the search ask of an embedding model.
//!
//! The model sits behind [`Embedder`]; the entry layer implements it over
//! core's AI service, so every vector is routed, priced and governed there and
//! this crate makes no call of its own. A [`EmbedFailure`] says what to do
//! about a failed call: a rate limit, an outage or a missing configuration is
//! about the provider, so the run stops and the chunks stay queued; a rejection
//! is about the text that was sent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;

// Why: the index column is `vector(1536)`; a vector of another size cannot be
// stored.
pub const DIMENSIONS: usize = 1536;

pub type FailureCause = Arc<dyn std::error::Error + Send + Sync>;

/// Why an embedding call failed.
#[derive(Debug, Clone, thiserror::Error)]
pub enum EmbedFailure {
    #[error("the provider asked to slow down")]
    RateLimited,
    #[error("the provider is unavailable")]
    Unavailable(#[source] FailureCause),
    #[error("no provider is configured for this model")]
    NotConfigured(#[source] FailureCause),
    #[error("the provider rejected the request")]
    Rejected(#[source] FailureCause),
}

impl EmbedFailure {
    pub const fn is_systemic(&self) -> bool {
        !matches!(self, Self::Rejected(_))
    }
}

/// The vectors of one call, in input order, with what the call cost.
#[derive(Debug, Clone, PartialEq)]
pub struct Embedding {
    pub vectors: Vec<Vec<f32>>,
    pub input_tokens: u32,
    pub cost_microdollars: i64,
}

/// Turns texts into vectors; held as `Arc<dyn Embedder>` so the job and the
/// search share one and tests swap it, hence `#[async_trait]`.
#[async_trait]
pub trait Embedder: Send + Sync {
    fn fingerprint(&self) -> String;

    async fn embed(&self, texts: &[String]) -> Result<Embedding, EmbedFailure>;
}

pub fn vector_literal(vector: &[f32]) -> String {
    let parts: Vec<String> = vector.iter().map(ToString::to_string).collect();
    format!("[{}]", parts.join(","))
}
