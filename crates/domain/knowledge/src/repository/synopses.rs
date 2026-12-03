//! The synopsis queue over the chunk table, and the chunks that wait for one.
//!
//! A chunk wants a synopsis while the text it was written for
//! (`synopsis_hash`) is not its current text and no model refused it
//! (`synopsis_error`); storing one binds it to that text and clears the
//! chunk's vector, so it is embedded again with the new context. Every query
//! runs on the write pool, so a run reads back what it just wrote.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{ContentHash, KnowledgeChunkId};

use super::KnowledgeRepository;
use crate::error::KnowledgeError;
use crate::ingest::store::{EmbedTask, SynopsisTask, SynopsisWait, SynopsisWrite};

impl KnowledgeRepository {
    pub async fn list_unembedded(
        &self,
        fingerprint: &str,
        limit: i64,
        wait: SynopsisWait,
    ) -> Result<Vec<EmbedTask>, KnowledgeError> {
        let every = wait == SynopsisWait::Every;
        let headingless = wait == SynopsisWait::Headingless;
        Ok(sqlx::query_as!(
            EmbedTask,
            r#"SELECT c.id AS "id: KnowledgeChunkId", v.title, v.description, c.heading_path,
                      c.synopsis, c.content, c.content_hash AS "content_hash: ContentHash"
                 FROM knowledge_chunks c
                 JOIN knowledge_variants v ON v.document_id = c.document_id AND v.lang = c.lang
                WHERE NOT c.has_error
                  AND (c.embedded_at IS NULL OR c.embedding_fingerprint IS DISTINCT FROM $1)
                  AND NOT (($3::bool OR ($4::bool AND c.heading_path = ''))
                           AND c.synopsis IS NULL AND NOT c.synopsis_error)
                ORDER BY c.created_at, c.id
                LIMIT $2"#,
            fingerprint,
            limit,
            every,
            headingless
        )
        .fetch_all(&*self.write)
        .await?)
    }

    pub async fn list_synopsis_tasks(
        &self,
        limit: i64,
        every: bool,
    ) -> Result<Vec<SynopsisTask>, KnowledgeError> {
        Ok(sqlx::query_as!(
            SynopsisTask,
            r#"SELECT c.id AS "id: KnowledgeChunkId", c.lang, c.content,
                      c.content_hash AS "content_hash: ContentHash", v.body
                 FROM knowledge_chunks c
                 JOIN knowledge_variants v ON v.document_id = c.document_id AND v.lang = c.lang
                 JOIN knowledge_documents d ON d.id = c.document_id
                WHERE c.synopsis_hash IS DISTINCT FROM c.content_hash
                  AND NOT c.synopsis_error AND d.trashed_at IS NULL
                  AND ($2::bool OR c.heading_path = '')
                ORDER BY c.document_id, c.lang, c.sequence
                LIMIT $1"#,
            limit,
            every
        )
        .fetch_all(&*self.write)
        .await?)
    }

    pub async fn update_synopses(&self, writes: &[SynopsisWrite]) -> Result<u64, KnowledgeError> {
        let ids: Vec<String> = writes.iter().map(|w| w.id.as_str().to_owned()).collect();
        let texts: Vec<String> = writes.iter().map(|w| w.text.clone()).collect();
        let hashes: Vec<String> = writes
            .iter()
            .map(|w| w.content_hash.as_str().to_owned())
            .collect();
        let done = sqlx::query!(
            "UPDATE knowledge_chunks c
                SET synopsis = u.synopsis, synopsis_hash = u.content_hash, embedded_at = NULL
               FROM UNNEST($1::text[], $2::text[], $3::text[]) AS u(id, synopsis, content_hash)
              WHERE c.id = u.id AND c.content_hash = u.content_hash",
            ids.as_slice(),
            texts.as_slice(),
            hashes.as_slice()
        )
        .execute(&*self.write)
        .await?;
        Ok(done.rows_affected())
    }

    pub async fn set_synopsis_errors(
        &self,
        chunks: &[KnowledgeChunkId],
    ) -> Result<(), KnowledgeError> {
        let ids: Vec<String> = chunks.iter().map(|id| id.as_str().to_owned()).collect();
        sqlx::query!(
            "UPDATE knowledge_chunks SET synopsis_error = true WHERE id = ANY($1::text[])",
            ids.as_slice()
        )
        .execute(&*self.write)
        .await?;
        Ok(())
    }
}
