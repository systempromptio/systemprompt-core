//! Putting variants back on the index queue.
//!
//! A trash, a restore or an admin reindex changes what the index must hold
//! without changing any content hash, so the variants are queued again with
//! their `indexed_hash` cleared: the indexer then re-cuts a variant that is
//! eligible and purges one that is not.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;

use crate::error::KnowledgeError;

pub(super) async fn requeue_documents(
    conn: &mut PgConnection,
    documents: &[String],
) -> Result<i64, KnowledgeError> {
    sqlx::query!(
        "UPDATE knowledge_variants SET indexed_hash = NULL WHERE document_id = ANY($1::text[])",
        documents
    )
    .execute(&mut *conn)
    .await?;
    let queued = sqlx::query_scalar!(
        r#"WITH queued AS (
               INSERT INTO knowledge_index_jobs (document_id, lang, content_hash)
               SELECT document_id, lang, content_hash FROM knowledge_variants
                WHERE document_id = ANY($1::text[])
               ON CONFLICT (document_id, lang, content_hash) DO UPDATE SET
                      state = 'pending', attempts = 0, last_error = NULL,
                      updated_at = CURRENT_TIMESTAMP
               RETURNING 1)
           SELECT COUNT(*) AS "queued!" FROM queued"#,
        documents
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(queued)
}
