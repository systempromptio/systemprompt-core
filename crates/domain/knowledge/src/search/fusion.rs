//! Reciprocal Rank Fusion of the vector and text arms, as dynbrain fuses them.
//!
//! A chunk scores `1 / (60 + rank)` in each arm that returned it (rank from 0)
//! and the scores add up. Equal scores keep the order in which the chunks were
//! first seen: the vector arm's, then the text arm's. Core's brain fuses its
//! fact tiers the same way (`recall::fusion`) but over weighted tiers of facts,
//! so the two keep their own functions.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_identifiers::KnowledgeChunkId as ChunkId;

pub const RRF_K: f64 = 60.0;

pub fn fuse(vector: &[ChunkId], text: &[ChunkId]) -> Vec<(ChunkId, f64)> {
    let mut fused: Vec<(ChunkId, f64)> = Vec::new();
    let mut slots: HashMap<ChunkId, usize> = HashMap::new();
    for arm in [vector, text] {
        for (rank, chunk) in arm.iter().enumerate() {
            let gain = 1.0 / (RRF_K + rank as f64);
            let slot = *slots.entry(chunk.clone()).or_insert_with(|| {
                fused.push((chunk.clone(), 0.0));
                fused.len() - 1
            });
            fused[slot].1 += gain;
        }
    }
    fused.sort_by(|left, right| right.1.total_cmp(&left.1));
    fused
}
