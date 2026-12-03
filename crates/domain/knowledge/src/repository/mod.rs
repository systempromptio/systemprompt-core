//! [`KnowledgeRepository`]: the reads and writes over the knowledge tables.
//!
//! Every query is a checked `sqlx::query!` macro with its entry in this
//! crate's `.sqlx/` cache, except those of `arms`: the `embedding` column
//! exists only where pgvector was found, so the statements that name it are
//! prepared at run time and only once the column is known to exist, and the
//! text arm shares their access and filter clause.
//! The repository implements the index, search and asset ports
//! ([`crate::ingest::store::IndexStore`],
//! [`crate::search::store::SearchStore`],
//! [`crate::assets::store::AssetStore`]). Every write that changes a space's
//! tree or its grants first locks the space row (`FOR UPDATE`), so two such
//! writes on one space run one after the other, and rewrites the access closure
//! of the documents it affects before it commits: retrieval never sees a tree
//! and a closure that disagree.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod arms;
mod asset_store;
mod chunks;
mod closure;
mod console;
mod documents;
mod grants;
mod index_store;
mod levels;
mod queue;
mod readers;
mod rows;
mod search_store;
mod spaces;
mod synopses;
mod tree;
mod variants;
mod vectors;

use std::sync::{Arc, OnceLock};

use sqlx::PgPool;
use systemprompt_database::DbPool;

pub use console::KnowledgeStoreFigures;
pub use readers::{ReadableDocument, VariantTitle};
pub use variants::VariantSave;

use crate::error::KnowledgeError;
use crate::ingest::store::IndexStoreError;

/// The knowledge store over the instance's read and write pools.
#[derive(Debug, Clone)]
pub struct KnowledgeRepository {
    read: Arc<PgPool>,
    write: Arc<PgPool>,
    vectors: Arc<OnceLock<bool>>,
}

impl KnowledgeRepository {
    #[must_use]
    pub fn new(db: &DbPool) -> Self {
        Self::from_pools(db.pool(), db.write_pool())
    }

    #[must_use]
    pub fn from_pools(read: Arc<PgPool>, write: Arc<PgPool>) -> Self {
        Self {
            read,
            write,
            vectors: Arc::new(OnceLock::new()),
        }
    }
}

fn store_error(error: impl Into<KnowledgeError>) -> IndexStoreError {
    IndexStoreError(Box::new(error.into()))
}
