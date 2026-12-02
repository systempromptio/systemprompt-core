//! Documents: create, read, list and change how they show.
//!
//! Creating a document rewrites its access closure in the same transaction.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId, UserId};

use super::KnowledgeRepository;
use super::closure::{lock_space, rewrite_access};
use super::rows::DocumentRow;
use crate::error::KnowledgeError;
use crate::model::input::check_icon;
use crate::model::{KnowledgeDocument, NewKnowledgeDocument, RagMode, is_document_slug};

pub(super) const SIBLING_SLUG: &str = "idx_knowledge_documents_sibling_slug";

impl KnowledgeRepository {
    pub async fn insert_document(
        &self,
        document: &NewKnowledgeDocument,
        author: &UserId,
    ) -> Result<KnowledgeDocument, KnowledgeError> {
        check_new(document)?;
        let mut tx = self.write.begin().await?;
        let owner = lock_space(&mut tx, &document.space).await?;
        if let Some(parent) = &document.parent {
            let found = find_document_in(&mut tx, parent).await?;
            let parent_row =
                found.ok_or_else(|| KnowledgeError::DocumentNotFound(parent.clone()))?;
            if parent_row.space != document.space {
                return Err(KnowledgeError::MoveAcrossSpaces(parent.clone()));
            }
            if parent_row.trashed_at.is_some() {
                return Err(KnowledgeError::Trashed(parent.clone()));
            }
        }
        let id = KnowledgeDocumentId::generate();
        let row = sqlx::query_as!(
            DocumentRow,
            r#"INSERT INTO knowledge_documents (id, space_id, parent_id, position, slug, icon, rag_mode, created_by)
               VALUES ($1, $2, $3, COALESCE($4::int4, (SELECT COALESCE(MAX(position) + 1, 0)
                                                         FROM knowledge_documents
                                                        WHERE space_id = $2
                                                          AND parent_id IS NOT DISTINCT FROM $3)),
                       $5, $6, $7, $8)
               RETURNING id AS "id: KnowledgeDocumentId", space_id AS "space_id: KnowledgeSpaceId", parent_id AS "parent_id: KnowledgeDocumentId", position, slug, icon, rag_mode, inherit_access, created_by AS "created_by: UserId", created_at, updated_at, trashed_at"#,
            id as _,
            document.space as _,
            document.parent.as_ref() as _,
            document.position,
            document.slug,
            document.icon,
            document.rag_mode.as_str(),
            author as _
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| sibling_taken(error, &document.slug))?;
        let created = KnowledgeDocument::try_from(row)?;
        rewrite_access(&mut tx, &document.space, owner.as_ref(), Some(&created.id)).await?;
        tx.commit().await?;
        Ok(created)
    }

    pub async fn find_document(
        &self,
        document: &KnowledgeDocumentId,
    ) -> Result<Option<KnowledgeDocument>, KnowledgeError> {
        let mut conn = self.read.acquire().await?;
        find_document_in(&mut conn, document).await
    }

    pub async fn list_documents(
        &self,
        space: &KnowledgeSpaceId,
    ) -> Result<Vec<KnowledgeDocument>, KnowledgeError> {
        sqlx::query_as!(
            DocumentRow,
            r#"SELECT id AS "id: KnowledgeDocumentId", space_id AS "space_id: KnowledgeSpaceId", parent_id AS "parent_id: KnowledgeDocumentId", position, slug, icon, rag_mode, inherit_access, created_by AS "created_by: UserId", created_at, updated_at, trashed_at
                 FROM knowledge_documents WHERE space_id = $1
                ORDER BY parent_id NULLS FIRST, position, id"#,
            space as _
        )
        .fetch_all(&*self.read)
        .await?
        .into_iter()
        .map(KnowledgeDocument::try_from)
        .collect()
    }

    pub async fn list_children(
        &self,
        space: &KnowledgeSpaceId,
        parent: Option<&KnowledgeDocumentId>,
    ) -> Result<Vec<KnowledgeDocument>, KnowledgeError> {
        sqlx::query_as!(
            DocumentRow,
            r#"SELECT id AS "id: KnowledgeDocumentId", space_id AS "space_id: KnowledgeSpaceId", parent_id AS "parent_id: KnowledgeDocumentId", position, slug, icon, rag_mode, inherit_access, created_by AS "created_by: UserId", created_at, updated_at, trashed_at
                 FROM knowledge_documents
                WHERE space_id = $1 AND parent_id IS NOT DISTINCT FROM $2 AND trashed_at IS NULL
                ORDER BY position, id"#,
            space as _,
            parent as _,
        )
        .fetch_all(&*self.read)
        .await?
        .into_iter()
        .map(KnowledgeDocument::try_from)
        .collect()
    }

    pub async fn list_trashed_documents(
        &self,
        space: &KnowledgeSpaceId,
    ) -> Result<Vec<KnowledgeDocument>, KnowledgeError> {
        sqlx::query_as!(
            DocumentRow,
            r#"SELECT id AS "id: KnowledgeDocumentId", space_id AS "space_id: KnowledgeSpaceId", parent_id AS "parent_id: KnowledgeDocumentId", position, slug, icon, rag_mode, inherit_access, created_by AS "created_by: UserId", created_at, updated_at, trashed_at
                 FROM knowledge_documents
                WHERE space_id = $1 AND trashed_at IS NOT NULL
                ORDER BY trashed_at DESC, id"#,
            space as _
        )
        .fetch_all(&*self.read)
        .await?
        .into_iter()
        .map(KnowledgeDocument::try_from)
        .collect()
    }

    pub async fn update_document_look(
        &self,
        document: &KnowledgeDocumentId,
        icon: Option<&str>,
        rag_mode: RagMode,
    ) -> Result<Option<KnowledgeDocument>, KnowledgeError> {
        check_icon(icon)?;
        sqlx::query_as!(
            DocumentRow,
            r#"UPDATE knowledge_documents SET icon = $2, rag_mode = $3, updated_at = CURRENT_TIMESTAMP
                WHERE id = $1
               RETURNING id AS "id: KnowledgeDocumentId", space_id AS "space_id: KnowledgeSpaceId", parent_id AS "parent_id: KnowledgeDocumentId", position, slug, icon, rag_mode, inherit_access, created_by AS "created_by: UserId", created_at, updated_at, trashed_at"#,
            document as _,
            icon,
            rag_mode.as_str()
        )
        .fetch_optional(&*self.write)
        .await?
        .map(KnowledgeDocument::try_from)
        .transpose()
    }
}

fn check_new(document: &NewKnowledgeDocument) -> Result<(), KnowledgeError> {
    if !is_document_slug(&document.slug) {
        return Err(crate::model::KnowledgeInputError::InvalidSlug(document.slug.clone()).into());
    }
    check_icon(document.icon.as_deref())?;
    Ok(())
}

pub(super) async fn find_document_in(
    conn: &mut PgConnection,
    document: &KnowledgeDocumentId,
) -> Result<Option<KnowledgeDocument>, KnowledgeError> {
    sqlx::query_as!(
        DocumentRow,
        r#"SELECT id AS "id: KnowledgeDocumentId", space_id AS "space_id: KnowledgeSpaceId", parent_id AS "parent_id: KnowledgeDocumentId", position, slug, icon, rag_mode, inherit_access, created_by AS "created_by: UserId", created_at, updated_at, trashed_at FROM knowledge_documents WHERE id = $1"#,
        document as _
    )
    .fetch_optional(&mut *conn)
    .await?
    .map(KnowledgeDocument::try_from)
    .transpose()
}

// Why: two live siblings cannot share a slug; that is the caller's input,
// not a store failure.
pub(super) fn sibling_taken(error: sqlx::Error, slug: &str) -> KnowledgeError {
    match &error {
        sqlx::Error::Database(db) if db.constraint() == Some(SIBLING_SLUG) => {
            KnowledgeError::SiblingSlugTaken {
                slug: slug.to_owned(),
            }
        },
        _ => KnowledgeError::Database(error),
    }
}
