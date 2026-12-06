//! The reads behind the operator's capture backfill.
//!
//! They return live documents that have a head and sit at the root or in a
//! live folder, in id order, narrowed to a set of folders and to an owner, and
//! the head re-read under a share lock on
//! the document and its folder inside the transaction that re-emits it. A
//! document in a trashed folder is excluded by both, as search excludes it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::{
    DocumentFolderId, DocumentId, DocumentRevisionId, DocumentTemplateId, UserId,
};

use super::documents::{DocumentRepository, DocumentRow};
use super::rows::RepoResult;
use crate::documents::models::Document;

#[derive(Debug, Clone, Copy)]
pub struct HeadScan<'a> {
    pub folders: Option<&'a [DocumentFolderId]>,
    pub owner: Option<&'a UserId>,
    pub after: Option<&'a DocumentId>,
    pub limit: i64,
}

impl DocumentRepository {
    pub async fn list_head_documents(&self, scan: HeadScan<'_>) -> RepoResult<Vec<Document>> {
        let folders: Option<Vec<String>> = scan
            .folders
            .map(|ids| ids.iter().map(ToString::to_string).collect());
        sqlx::query_as!(
            DocumentRow,
            r#"SELECT d.id::text AS "id!: DocumentId",
                      d.folder_id::text AS "folder_id: DocumentFolderId",
                      d.name, d.format, d.mime_type,
                      d.head_revision_id::text AS "head_revision_id: DocumentRevisionId",
                      d.template_id AS "template_id: DocumentTemplateId",
                      d.owner_user_id AS "owner_user_id: UserId",
                      d.created_by AS "created_by: UserId",
                      d.created_at, d.updated_at, d.deleted_at AS trashed_at,
                      d.trashed_by AS "trashed_by: UserId"
               FROM documents d
               LEFT JOIN document_folders f ON f.id = d.folder_id
               WHERE d.deleted_at IS NULL
                 AND (d.folder_id IS NULL OR f.deleted_at IS NULL)
                 AND d.head_revision_id IS NOT NULL
                 AND ($1::text[] IS NULL OR d.folder_id = ANY($1::text[]::uuid[]))
                 AND ($2::text IS NULL OR d.owner_user_id = $2)
                 AND ($3::text IS NULL OR d.id > $3::text::uuid)
               ORDER BY d.id LIMIT $4"#,
            folders.as_deref(),
            scan.owner as _,
            scan.after as _,
            scan.limit.max(1),
        )
        .fetch_all(&*self.pools.write)
        .await?
        .into_iter()
        .map(Document::try_from)
        .collect()
    }

    pub async fn lock_head(
        conn: &mut PgConnection,
        document: &DocumentId,
    ) -> RepoResult<Option<DocumentRevisionId>> {
        Ok(sqlx::query_scalar!(
            r#"SELECT d.head_revision_id::text AS "head: DocumentRevisionId"
               FROM documents d
               WHERE d.id = $1::text::uuid AND d.deleted_at IS NULL
                 AND (d.folder_id IS NULL OR EXISTS (
                     SELECT 1 FROM document_folders f
                     WHERE f.id = d.folder_id AND f.deleted_at IS NULL
                     FOR SHARE))
               FOR SHARE OF d"#,
            document as _,
        )
        .fetch_optional(conn)
        .await?
        .flatten())
    }
}
