//! Indexing the knowledge base: cut, hash, plan and embed.
//!
//! Writing a document queues it; nothing is indexed inside the request. The
//! [`job::KnowledgeIndexJob`] works the queue through an [`indexer::Indexer`]
//! over the [`store::IndexStore`] port. Documents are cut by the dynbrain
//! [`chunker`] (300 words, 50 of overlap, heading trail per chunk), each chunk
//! is hashed ([`hash`]) and matched to the stored ones ([`reindex`]) so an
//! edit embeds only new text, and vectors come from an [`embed::Embedder`] the
//! entry layer implements over core's AI service, in batches that bisect around
//! a refused text ([`bisect`]). Before embedding, the chunks the context
//! strategy situates by a model's one-sentence synopsis get it ([`synopses`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod bisect;
pub mod chunker;
pub mod embed;
pub mod hash;
pub mod indexer;
pub mod job;
pub mod reindex;
pub mod store;
pub mod synopses;
pub mod text;
