//! Moving documents in their tree, trashing and restoring them.
//!
//! A move rewrites the access closure of the moved document and its subtree
//! in the same transaction. Trashing stamps the whole subtree; restoring
//! clears the stamp only from the documents trashed with the restored one.
//! Both queue the subtree's variants again, so the index drops what was
//! trashed and takes back what was restored.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use sqlx::PgConnection;
use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId, UserId};

use super::KnowledgeRepository;
use super::closure::{list_tree, lock_space, rewrite_access};
use super::documents::{find_document_in, sibling_taken};
use super::queue::requeue_documents;
use super::rows::DocumentRow;
use crate::access::subtree;
use crate::error::KnowledgeError;
use crate::model::{KnowledgeDocument, KnowledgeDocumentMove};

impl KnowledgeRepository {
    pub async fn move_document(
        &self,
        document: &KnowledgeDocumentId,
        target: &KnowledgeDocumentMove,
    ) -> Result<KnowledgeDocument, KnowledgeError> {
        let mut tx = self.write.begin().await?;
        let current = find_document_in(&mut tx, document)
            .await?
            .ok_or_else(|| KnowledgeError::DocumentNotFound(document.clone()))?;
        let owner = lock_space(&mut tx, &current.space).await?;
        if let Some(parent) = &target.parent {
            check_parent(&mut tx, &current.space, document, parent).await?;
        }
        let parent = target.parent.as_ref().map(KnowledgeDocumentId::as_str);
        if let Some(position) = target.position {
            sqlx::query!(
                "UPDATE knowledge_documents SET position = position + 1
                  WHERE space_id = $1 AND parent_id IS NOT DISTINCT FROM $2
                    AND position >= $3 AND id <> $4",
                current.space as _,
                parent,
                position,
                document as _
            )
            .execute(&mut *tx)
            .await?;
        }
        let row = sqlx::query_as!(
            DocumentRow,
            r#"UPDATE knowledge_documents
                  SET parent_id = $2,
                      position = COALESCE($3::int4, (SELECT COALESCE(MAX(position) + 1, 0)
                                                       FROM knowledge_documents
                                                      WHERE space_id = $4
                                                        AND parent_id IS NOT DISTINCT FROM $2
                                                        AND id <> $1)),
                      updated_at = CURRENT_TIMESTAMP
                WHERE id = $1
               RETURNING id AS "id: KnowledgeDocumentId", space_id AS "space_id: KnowledgeSpaceId", parent_id AS "parent_id: KnowledgeDocumentId", position, slug, icon, rag_mode, inherit_access, created_by AS "created_by: UserId", created_at, updated_at, trashed_at"#,
            document as _,
            parent,
            target.position,
            current.space as _
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| sibling_taken(error, &current.slug))?;
        let moved = KnowledgeDocument::try_from(row)?;
        rewrite_access(&mut tx, &current.space, owner.as_ref(), Some(document)).await?;
        tx.commit().await?;
        Ok(moved)
    }

    pub async fn trash_document(
        &self,
        document: &KnowledgeDocumentId,
    ) -> Result<KnowledgeDocument, KnowledgeError> {
        self.set_trashed(document, true).await
    }

    pub async fn restore_document(
        &self,
        document: &KnowledgeDocumentId,
    ) -> Result<KnowledgeDocument, KnowledgeError> {
        self.set_trashed(document, false).await
    }

    async fn set_trashed(
        &self,
        document: &KnowledgeDocumentId,
        trash: bool,
    ) -> Result<KnowledgeDocument, KnowledgeError> {
        let mut tx = self.write.begin().await?;
        let current = find_document_in(&mut tx, document)
            .await?
            .ok_or_else(|| KnowledgeError::DocumentNotFound(document.clone()))?;
        lock_space(&mut tx, &current.space).await?;
        let nodes = list_tree(&mut tx, &current.space).await?;
        let ids: Vec<String> = subtree(&nodes, document)
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect();
        if trash {
            sqlx::query!(
                "UPDATE knowledge_documents SET trashed_at = $2, updated_at = $2
                  WHERE id = ANY($1::text[]) AND trashed_at IS NULL",
                ids.as_slice(),
                Utc::now()
            )
            .execute(&mut *tx)
            .await?;
        } else if let Some(trashed_at) = current.trashed_at {
            sqlx::query!(
                "UPDATE knowledge_documents SET trashed_at = NULL, updated_at = CURRENT_TIMESTAMP
                  WHERE id = ANY($1::text[]) AND trashed_at = $2",
                ids.as_slice(),
                trashed_at
            )
            .execute(&mut *tx)
            .await
            .map_err(|error| sibling_taken(error, &current.slug))?;
        }
        requeue_documents(&mut tx, &ids).await?;
        let updated = find_document_in(&mut tx, document)
            .await?
            .ok_or_else(|| KnowledgeError::DocumentNotFound(document.clone()))?;
        tx.commit().await?;
        Ok(updated)
    }
}

async fn check_parent(
    conn: &mut PgConnection,
    space: &KnowledgeSpaceId,
    document: &KnowledgeDocumentId,
    parent: &KnowledgeDocumentId,
) -> Result<(), KnowledgeError> {
    let nodes = list_tree(conn, space).await?;
    if subtree(&nodes, document).contains(parent) {
        return Err(KnowledgeError::MoveIntoOwnSubtree(document.clone()));
    }
    if nodes.iter().any(|node| &node.id == parent) {
        return Ok(());
    }
    let exists = find_document_in(conn, parent).await?.is_some();
    Err(if exists {
        KnowledgeError::MoveAcrossSpaces(document.clone())
    } else {
        KnowledgeError::DocumentNotFound(parent.clone())
    })
}
