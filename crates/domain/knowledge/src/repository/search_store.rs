//! The search port over the knowledge tables.
//!
//! The two ranked arms are `super::arms`; the passages are read once, by
//! id, with the title of the variant each chunk was cut from.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use systemprompt_identifiers::{KnowledgeChunkId, KnowledgeDocumentId, KnowledgeSpaceId};

use super::{KnowledgeRepository, arms, store_error};
use crate::ingest::store::{IndexStoreError, VectorSupport};
use crate::search::scope::ReaderScope;
use crate::search::store::{KnowledgeSearchFilters, Passage, SearchStore, VectorQuery};

#[async_trait]
impl SearchStore for KnowledgeRepository {
    async fn vector_support(&self) -> Result<VectorSupport, IndexStoreError> {
        self.get_vector_support().await.map_err(store_error)
    }

    async fn vector_arm(
        &self,
        scope: &ReaderScope,
        filters: &KnowledgeSearchFilters,
        query: &VectorQuery<'_>,
        limit: i64,
    ) -> Result<Vec<KnowledgeChunkId>, IndexStoreError> {
        if self.get_vector_support().await.map_err(store_error)? == VectorSupport::Unavailable {
            return Ok(Vec::new());
        }
        arms::vector_arm(&self.read, scope, filters, query, limit)
            .await
            .map_err(store_error)
    }

    async fn text_arm(
        &self,
        scope: &ReaderScope,
        filters: &KnowledgeSearchFilters,
        query: &str,
        limit: i64,
    ) -> Result<Vec<KnowledgeChunkId>, IndexStoreError> {
        arms::text_arm(&self.read, scope, filters, query, limit)
            .await
            .map_err(store_error)
    }

    async fn passages(&self, chunks: &[KnowledgeChunkId]) -> Result<Vec<Passage>, IndexStoreError> {
        let ids: Vec<String> = chunks.iter().map(|id| id.as_str().to_owned()).collect();
        let rows = sqlx::query!(
            r#"SELECT c.id AS "id: KnowledgeChunkId",
                      c.document_id AS "document_id: KnowledgeDocumentId",
                      d.space_id AS "space_id: KnowledgeSpaceId",
                      v.title, c.heading_path, c.lang, c.sequence, c.content
                 FROM knowledge_chunks c
                 JOIN knowledge_documents d ON d.id = c.document_id
                 JOIN knowledge_variants v ON v.document_id = c.document_id AND v.lang = c.lang
                WHERE c.id = ANY($1::text[])"#,
            ids.as_slice()
        )
        .fetch_all(&*self.read)
        .await
        .map_err(store_error)?;
        Ok(rows
            .into_iter()
            .map(|row| Passage {
                chunk: row.id,
                document: row.document_id,
                space: row.space_id,
                title: row.title,
                heading_path: row.heading_path,
                lang: row.lang,
                sequence: row.sequence,
                content: row.content,
            })
            .collect())
    }
}
