//! The index port over the knowledge tables.
//!
//! The queue is `knowledge_index_jobs`: a claim moves a batch of pending
//! jobs (and running ones left behind by a stopped replica) to running and
//! returns their variants, a settle marks the variant's running jobs done.
//! A variant is eligible when its document is not trashed and its
//! `rag_mode` is `always`, or `default` with the first matching active
//! rule saying `include`. Applying a plan renumbers the kept chunks, adds
//! the new ones with the variant language's text-search configuration and
//! records the hash they were cut from, in one transaction.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;

use async_trait::async_trait;
use systemprompt_identifiers::{ContentHash, KnowledgeChunkId, KnowledgeDocumentId};

use super::{KnowledgeRepository, arms, store_error};
use crate::ingest::bisect::{Spend, Vectored};
use crate::ingest::reindex::{ReindexPlan, StoredChunk};
use crate::ingest::store::{
    EmbedTask, IndexSource, IndexStore, IndexStoreError, KnowledgeVariantKey, SynopsisTask,
    SynopsisWait, SynopsisWrite, VectorSupport,
};

#[async_trait]
impl IndexStore for KnowledgeRepository {
    async fn vector_support(&self) -> Result<VectorSupport, IndexStoreError> {
        self.get_vector_support().await.map_err(store_error)
    }

    async fn claim_queued(&self, limit: i64) -> Result<Vec<KnowledgeVariantKey>, IndexStoreError> {
        let rows = sqlx::query!(
            r#"WITH picked AS (
                   SELECT id FROM knowledge_index_jobs
                    WHERE state = 'pending'
                       OR (state = 'running' AND updated_at < CURRENT_TIMESTAMP - INTERVAL '15 minutes')
                    ORDER BY created_at, id
                    LIMIT $1
                    FOR UPDATE SKIP LOCKED)
               UPDATE knowledge_index_jobs j
                  SET state = 'running', attempts = j.attempts + 1, updated_at = CURRENT_TIMESTAMP
                 FROM picked WHERE j.id = picked.id
               RETURNING j.document_id AS "document_id: KnowledgeDocumentId", j.lang"#,
            limit
        )
        .fetch_all(&*self.write)
        .await
        .map_err(store_error)?;
        let mut seen = BTreeSet::new();
        Ok(rows
            .into_iter()
            .map(|row| KnowledgeVariantKey::new(row.document_id, row.lang))
            .filter(|key| seen.insert(key.clone()))
            .collect())
    }

    async fn source(
        &self,
        variant: &KnowledgeVariantKey,
    ) -> Result<Option<IndexSource>, IndexStoreError> {
        let row = sqlx::query!(
            r#"SELECT v.title, v.description, v.body,
                      v.content_hash AS "content_hash: ContentHash",
                      v.indexed_hash AS "indexed_hash: ContentHash",
                      (d.trashed_at IS NULL AND CASE d.rag_mode
                          WHEN 'always' THEN true
                          WHEN 'never' THEN false
                          ELSE COALESCE((SELECT r.mode = 'include' FROM knowledge_rag_rules r
                                          WHERE r.active
                                            AND (r.scope = 'all'
                                                 OR (r.scope = 'space' AND r.space_id = d.space_id)
                                                 OR (r.scope = 'document' AND r.document_id = d.id))
                                          ORDER BY r.sequence, r.id LIMIT 1), false)
                       END) AS "eligible!"
                 FROM knowledge_variants v
                 JOIN knowledge_documents d ON d.id = v.document_id
                WHERE v.document_id = $1 AND v.lang = $2"#,
            variant.document as _,
            variant.lang
        )
        .fetch_optional(&*self.read)
        .await
        .map_err(store_error)?;
        Ok(row.map(|row| IndexSource {
            title: row.title,
            description: row.description,
            body: row.body,
            content_hash: row.content_hash,
            indexed_hash: row.indexed_hash,
            eligible: row.eligible,
        }))
    }

    async fn stored_chunks(
        &self,
        variant: &KnowledgeVariantKey,
    ) -> Result<Vec<StoredChunk>, IndexStoreError> {
        Ok(sqlx::query_as!(
            StoredChunk,
            r#"SELECT id AS "id: KnowledgeChunkId", content_hash AS "content_hash: ContentHash"
                 FROM knowledge_chunks WHERE document_id = $1 AND lang = $2
                ORDER BY sequence"#,
            variant.document as _,
            variant.lang
        )
        .fetch_all(&*self.read)
        .await
        .map_err(store_error)?)
    }

    async fn apply(
        &self,
        variant: &KnowledgeVariantKey,
        content_hash: &ContentHash,
        plan: &ReindexPlan,
    ) -> Result<(), IndexStoreError> {
        super::chunks::apply_plan(&self.write, variant, content_hash, plan)
            .await
            .map_err(store_error)
    }

    async fn purge(&self, variant: &KnowledgeVariantKey) -> Result<(), IndexStoreError> {
        let mut tx = self.write.begin().await.map_err(store_error)?;
        sqlx::query!(
            "DELETE FROM knowledge_chunks WHERE document_id = $1 AND lang = $2",
            variant.document as _,
            variant.lang
        )
        .execute(&mut *tx)
        .await
        .map_err(store_error)?;
        sqlx::query!(
            "UPDATE knowledge_variants SET indexed_hash = NULL WHERE document_id = $1 AND lang = $2",
            variant.document as _,
            variant.lang
        )
        .execute(&mut *tx)
        .await
        .map_err(store_error)?;
        tx.commit().await.map_err(store_error)
    }

    async fn settle(&self, variant: &KnowledgeVariantKey) -> Result<(), IndexStoreError> {
        sqlx::query!(
            "UPDATE knowledge_index_jobs
                SET state = 'done', last_error = NULL, updated_at = CURRENT_TIMESTAMP
              WHERE document_id = $1 AND lang = $2 AND state = 'running'",
            variant.document as _,
            variant.lang
        )
        .execute(&*self.write)
        .await
        .map_err(store_error)?;
        Ok(())
    }

    async fn unembedded(
        &self,
        fingerprint: &str,
        limit: i64,
    ) -> Result<Vec<EmbedTask>, IndexStoreError> {
        self.list_unembedded(fingerprint, limit, SynopsisWait::Nothing)
            .await
            .map_err(store_error)
    }

    async fn unembedded_after(
        &self,
        fingerprint: &str,
        limit: i64,
        wait: SynopsisWait,
    ) -> Result<Vec<EmbedTask>, IndexStoreError> {
        self.list_unembedded(fingerprint, limit, wait)
            .await
            .map_err(store_error)
    }

    async fn synopsis_tasks(
        &self,
        limit: i64,
        every: bool,
    ) -> Result<Vec<SynopsisTask>, IndexStoreError> {
        self.list_synopsis_tasks(limit, every)
            .await
            .map_err(store_error)
    }

    async fn store_synopses(&self, writes: &[SynopsisWrite]) -> Result<u64, IndexStoreError> {
        self.update_synopses(writes).await.map_err(store_error)
    }

    async fn mark_synopsis_errors(
        &self,
        chunks: &[KnowledgeChunkId],
    ) -> Result<(), IndexStoreError> {
        self.set_synopsis_errors(chunks).await.map_err(store_error)
    }

    async fn store_vectors(
        &self,
        fingerprint: &str,
        vectors: &[Vectored],
    ) -> Result<(), IndexStoreError> {
        if vectors.is_empty() {
            return Ok(());
        }
        arms::store_vectors(&self.write, fingerprint, vectors)
            .await
            .map_err(store_error)
    }

    async fn mark_rejected(&self, chunks: &[KnowledgeChunkId]) -> Result<(), IndexStoreError> {
        let ids: Vec<String> = chunks.iter().map(|id| id.as_str().to_owned()).collect();
        sqlx::query!(
            "UPDATE knowledge_chunks SET has_error = true WHERE id = ANY($1::text[])",
            ids.as_slice()
        )
        .execute(&*self.write)
        .await
        .map_err(store_error)?;
        Ok(())
    }

    async fn record_spends(
        &self,
        fingerprint: &str,
        spends: &[Spend],
    ) -> Result<(), IndexStoreError> {
        let inputs: Vec<i32> = spends
            .iter()
            .map(|spend| i32::try_from(spend.inputs).unwrap_or(i32::MAX))
            .collect();
        let tokens: Vec<i64> = spends
            .iter()
            .map(|spend| i64::from(spend.input_tokens))
            .collect();
        let costs: Vec<i64> = spends.iter().map(|spend| spend.cost_microdollars).collect();
        sqlx::query!(
            "INSERT INTO knowledge_embedding_usage (fingerprint, inputs, input_tokens, cost_microdollars)
             SELECT $1, spent.inputs, spent.tokens, spent.cost
               FROM UNNEST($2::int4[], $3::int8[], $4::int8[]) AS spent(inputs, tokens, cost)",
            fingerprint,
            inputs.as_slice(),
            tokens.as_slice(),
            costs.as_slice()
        )
        .execute(&*self.write)
        .await
        .map_err(store_error)?;
        Ok(())
    }
}
