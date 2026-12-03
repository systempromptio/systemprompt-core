//! The admin console's figures, and queueing the whole knowledge base again.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};

use super::KnowledgeRepository;
use super::queue::requeue_documents;
use crate::error::KnowledgeError;

/// What the knowledge tables hold and how far the index has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnowledgeStoreFigures {
    pub spaces: i64,
    pub documents: i64,
    pub variants: i64,
    pub chunks: i64,
    pub assets: i64,
    pub pending_index: i64,
    pub failed_index: i64,
    pub last_indexed_at: Option<DateTime<Utc>>,
}

impl KnowledgeRepository {
    pub async fn get_figures(&self) -> Result<KnowledgeStoreFigures, KnowledgeError> {
        Ok(sqlx::query_as!(
            KnowledgeStoreFigures,
            r#"SELECT (SELECT COUNT(*) FROM knowledge_spaces) AS "spaces!",
                      (SELECT COUNT(*) FROM knowledge_documents WHERE trashed_at IS NULL) AS "documents!",
                      (SELECT COUNT(*) FROM knowledge_variants) AS "variants!",
                      (SELECT COUNT(*) FROM knowledge_chunks) AS "chunks!",
                      (SELECT COUNT(*) FROM knowledge_assets WHERE trashed_at IS NULL) AS "assets!",
                      (SELECT COUNT(*) FROM knowledge_index_jobs
                        WHERE state IN ('pending', 'running')) AS "pending_index!",
                      (SELECT COUNT(*) FROM knowledge_index_jobs WHERE state = 'failed') AS "failed_index!",
                      (SELECT MAX(updated_at) FROM knowledge_index_jobs WHERE state = 'done') AS last_indexed_at"#
        )
        .fetch_one(&*self.read)
        .await?)
    }

    pub async fn requeue_all(&self) -> Result<i64, KnowledgeError> {
        let mut tx = self.write.begin().await?;
        let documents = sqlx::query_scalar!("SELECT id FROM knowledge_documents")
            .fetch_all(&mut *tx)
            .await?;
        let queued = requeue_documents(&mut tx, &documents).await?;
        tx.commit().await?;
        Ok(queued)
    }
}
