//! Whether the vector arm of the index can run on this database.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::KnowledgeRepository;
use crate::error::KnowledgeError;

impl KnowledgeRepository {
    pub async fn get_vectors_enabled(&self) -> Result<bool, KnowledgeError> {
        Ok(
            sqlx::query_scalar!(r#"SELECT knowledge_enable_vectors() AS "enabled!""#)
                .fetch_one(&*self.write)
                .await?,
        )
    }
}
