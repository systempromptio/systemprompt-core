//! `systemprompt-knowledge`: the knowledge base store.
//!
//! Spaces hold a tree of documents; each document has one variant per
//! language of its space, every write of a variant is kept as a revision,
//! and a space declares typed properties its variants carry. Access is
//! granted to users, roles and groups on a space or a document and resolved
//! top-down into the access closure retrieval reads.
//!
//! - [`model`]: the wire types and the content hash.
//! - [`properties`]: checking a variant's values against its space.
//! - [`language`]: language codes and their text-search configuration.
//! - [`access`]: the inheritance rule and the caller's level.
//! - [`repository`]: [`KnowledgeRepository`], the reads and writes.
//! - [`schema`]: the declarative tables and the vector routine, whose
//!   [`KnowledgeRepository::get_vectors_enabled`] says whether pgvector is on.
//! - [`ingest`], [`search`], [`answer`], [`assets`]: the index, retrieval,
//!   answers over it and the files documents carry.
//! - [`extension`]: [`KnowledgeExtension`], the member contributing them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod access;
pub mod answer;
pub mod assets;
pub mod error;
pub mod extension;
pub mod ingest;
pub mod language;
pub mod model;
pub mod properties;
pub mod repository;
pub mod schema;
pub mod search;

pub use access::{ADMIN_ROLE, KnowledgeCaller, closure, inherited, space_level, subtree};
pub use error::KnowledgeError;
pub use extension::KnowledgeExtension;
pub use repository::KnowledgeRepository;
