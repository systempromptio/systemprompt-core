//! Embedding a batch, and finding the one text a provider refuses.
//!
//! A batch goes as one request. When it is refused it is split in half and
//! each half is tried once; only a half whose sibling embedded something is
//! split further, because that success proves the provider accepts requests.
//! If neither half embeds anything the failure says nothing about any text and
//! the run stops, marking nobody. A failure about the provider stops the run at
//! once; what was embedded so far is kept and the rest stays queued.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{ContentHash, KnowledgeChunkId};

use super::embed::{DIMENSIONS, EmbedFailure, Embedder, Embedding};

/// One text to embed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbedCandidate {
    pub id: KnowledgeChunkId,
    pub text: String,
    pub context_hash: ContentHash,
}

/// A vector for one candidate.
#[derive(Debug, Clone, PartialEq)]
pub struct Vectored {
    pub id: KnowledgeChunkId,
    pub vector: Vec<f32>,
    pub context_hash: ContentHash,
}

/// What one successful request cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spend {
    pub inputs: usize,
    pub input_tokens: u32,
    pub cost_microdollars: i64,
}

/// What a batch came to: vectors, the ids the provider refused, the requests
/// that were billed, and why the run stopped, if it did.
#[derive(Debug, Default, Clone)]
pub struct EmbeddingRun {
    pub vectors: Vec<Vectored>,
    pub rejected: Vec<KnowledgeChunkId>,
    pub spends: Vec<Spend>,
    pub stopped: Option<EmbedFailure>,
}

pub async fn embed_bisecting(embedder: &dyn Embedder, items: &[EmbedCandidate]) -> EmbeddingRun {
    let mut run = EmbeddingRun::default();
    let mut pending = vec![(0, items.len(), false)];
    while let Some((from, to, known_failing)) = pending.pop() {
        let slice = &items[from..to];
        if slice.is_empty() {
            continue;
        }
        let accepted = if known_failing {
            0
        } else {
            attempt(embedder, slice, &mut run).await
        };
        if run.stopped.is_some() {
            break;
        }
        if accepted > 0 || slice.len() == 1 {
            if accepted == 0 {
                run.rejected.push(slice[0].id.clone());
            }
            continue;
        }
        let middle = from + slice.len() / 2;
        let left = attempt(embedder, &items[from..middle], &mut run).await;
        if run.stopped.is_some() {
            break;
        }
        let right = attempt(embedder, &items[middle..to], &mut run).await;
        if run.stopped.is_some() {
            break;
        }
        if right == 0 && left > 0 {
            pending.push((middle, to, true));
        }
        if left == 0 && right > 0 {
            pending.push((from, middle, true));
        }
    }
    run
}

async fn attempt(
    embedder: &dyn Embedder,
    slice: &[EmbedCandidate],
    run: &mut EmbeddingRun,
) -> usize {
    let texts: Vec<String> = slice.iter().map(|item| item.text.clone()).collect();
    match embedder.embed(&texts).await {
        Ok(done) if usable(&done, slice.len()) => {
            let accepted = done.vectors.len();
            run.spends.push(Spend {
                inputs: texts.len(),
                input_tokens: done.input_tokens,
                cost_microdollars: done.cost_microdollars,
            });
            run.vectors.extend(
                slice
                    .iter()
                    .zip(done.vectors)
                    .map(|(item, vector)| Vectored {
                        id: item.id.clone(),
                        vector,
                        context_hash: item.context_hash.clone(),
                    }),
            );
            accepted
        },
        Ok(done) => {
            tracing::warn!(
                asked = slice.len(),
                returned = done.vectors.len(),
                "knowledge: the embedding provider returned vectors the index cannot hold"
            );
            0
        },
        Err(failure) if failure.is_systemic() => {
            tracing::warn!(%failure, "knowledge: embedding stopped, the chunks stay queued");
            run.stopped = Some(failure);
            0
        },
        Err(failure) => {
            tracing::warn!(%failure, asked = slice.len(), "knowledge: a batch was refused");
            0
        },
    }
}

fn usable(done: &Embedding, asked: usize) -> bool {
    !done.vectors.is_empty()
        && done.vectors.len() <= asked
        && done.vectors.iter().all(|vector| vector.len() == DIMENSIONS)
}
