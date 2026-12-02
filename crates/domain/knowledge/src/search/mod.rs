//! Retrieval: the hybrid search of the knowledge base, ported from dynbrain.
//!
//! [`service::Searcher`] runs one search: the reader's [`scope::ReaderScope`]
//! and the [`store::KnowledgeSearchFilters`] go inside both arms' SQL, so access is
//! applied before anything is ranked; the arms are fused ([`fusion`]),
//! collapsed ([`dedup`]) and cut into [`snippet`]s with highlights.
//! [`filter`] is the typed `where` over document properties.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod dedup;
pub mod filter;
pub mod fusion;
pub mod scope;
pub mod service;
pub mod snippet;
pub mod store;
