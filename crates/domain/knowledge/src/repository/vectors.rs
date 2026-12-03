//! Whether the vector arm of the index can run on this database.
//!
//! `knowledge_enable_vectors()` adds the column and its index when pgvector
//! can be had, so it is asked until it says yes; once it has, the answer is
//! kept for the life of the repository, because an extension once added is
//! not removed under a running instance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::KnowledgeRepository;
use crate::error::KnowledgeError;
use crate::ingest::store::VectorSupport;

impl KnowledgeRepository {
    pub async fn get_vectors_enabled(&self) -> Result<bool, KnowledgeError> {
        if let Some(enabled) = self.vectors.get() {
            return Ok(*enabled);
        }
        let enabled = sqlx::query_scalar!(r#"SELECT knowledge_enable_vectors() AS "enabled!""#)
            .fetch_one(&*self.write)
            .await?;
        if enabled {
            // Why: a concurrent first call may have set it already; both saw true.
            self.vectors.get_or_init(|| true);
        }
        Ok(enabled)
    }

    pub async fn get_vector_support(&self) -> Result<VectorSupport, KnowledgeError> {
        Ok(if self.get_vectors_enabled().await? {
            VectorSupport::Available
        } else {
            VectorSupport::Unavailable
        })
    }
}
