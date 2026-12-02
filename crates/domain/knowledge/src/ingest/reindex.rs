//! Incremental re-indexing: which chunks survive an edit and which are new.
//!
//! A chunk is matched to the stored one with the same hash, so a document whose
//! first paragraph changed keeps the vectors of every chunk after it. Matching
//! takes each stored chunk once; a document that repeats a passage keeps as many
//! of its copies as are stored and adds the rest. Sequence numbers always follow
//! the fresh cut.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_identifiers::{ContentHash, KnowledgeChunkId};

use super::chunker::Chunk;
use super::hash::chunk_hash;

/// A chunk the index already holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredChunk {
    pub id: KnowledgeChunkId,
    pub content_hash: ContentHash,
}

/// A chunk to write, with its place in the document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshChunk {
    pub sequence: i32,
    pub heading_path: String,
    pub content: String,
    pub content_hash: ContentHash,
}

/// A stored chunk that stays, moved to its new place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptChunk {
    pub id: KnowledgeChunkId,
    pub sequence: i32,
}

/// What one re-index writes: the chunks kept, the ones added and the ones gone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReindexPlan {
    pub kept: Vec<KeptChunk>,
    pub inserted: Vec<FreshChunk>,
    pub deleted: Vec<KnowledgeChunkId>,
}

impl ReindexPlan {
    pub const fn is_unchanged(&self) -> bool {
        self.inserted.is_empty() && self.deleted.is_empty()
    }
}

pub fn plan(stored: &[StoredChunk], fresh: &[Chunk]) -> ReindexPlan {
    let mut by_hash: HashMap<&str, Vec<KnowledgeChunkId>> = HashMap::new();
    for chunk in stored.iter().rev() {
        by_hash
            .entry(chunk.content_hash.as_str())
            .or_default()
            .push(chunk.id.clone());
    }
    let mut out = ReindexPlan::default();
    for (index, chunk) in fresh.iter().enumerate() {
        let sequence = i32::try_from(index).unwrap_or(i32::MAX);
        let hash = chunk_hash(&chunk.heading_path, &chunk.content);
        match by_hash.get_mut(hash.as_str()).and_then(Vec::pop) {
            Some(id) => out.kept.push(KeptChunk { id, sequence }),
            None => out.inserted.push(FreshChunk {
                sequence,
                heading_path: chunk.heading_path.clone(),
                content: chunk.content.clone(),
                content_hash: hash,
            }),
        }
    }
    let mut deleted: Vec<KnowledgeChunkId> = by_hash.into_values().flatten().collect();
    deleted.sort_unstable();
    out.deleted = deleted;
    out
}
