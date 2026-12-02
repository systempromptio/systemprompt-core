//! [`KnowledgeRepository`]: the reads and writes over the knowledge tables.
//!
//! Every query is a checked `sqlx::query!` macro with its entry in this
//! crate's `.sqlx/` cache. Every write that changes a space's tree or its
//! grants first locks the space row (`FOR UPDATE`), so two such writes on one
//! space run one after the other, and rewrites the access closure of the
//! documents it affects before it commits: retrieval never sees a tree and a
//! closure that disagree.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod closure;
mod documents;
mod grants;
mod levels;
mod rows;
mod spaces;
mod tree;
mod variants;
mod vectors;

use std::sync::Arc;

use sqlx::PgPool;
use systemprompt_database::DbPool;

/// The knowledge store over the instance's read and write pools.
#[derive(Debug, Clone)]
pub struct KnowledgeRepository {
    read: Arc<PgPool>,
    write: Arc<PgPool>,
}

impl KnowledgeRepository {
    #[must_use]
    pub fn new(db: &DbPool) -> Self {
        Self {
            read: db.pool(),
            write: db.write_pool(),
        }
    }

    #[must_use]
    pub const fn from_pools(read: Arc<PgPool>, write: Arc<PgPool>) -> Self {
        Self { read, write }
    }
}
