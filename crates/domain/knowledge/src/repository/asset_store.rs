//! The asset port over the knowledge tables.
//!
//! A caller's access to a document's files is their level in the access
//! closure: write or above attaches, read reads, and a trashed document's
//! files are reachable by nobody. Trashed files are never found. A new file
//! is recorded with no upload slot.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use systemprompt_identifiers::{KnowledgeAssetId, KnowledgeDocumentId, UserId};

use super::{KnowledgeRepository, store_error};
use crate::access::KnowledgeCaller;
use crate::assets::store::{AssetAccess, AssetStore, KnowledgeAsset, NewKnowledgeAsset};
use crate::ingest::store::IndexStoreError;
use crate::model::KnowledgeLevel;

#[async_trait]
impl AssetStore for KnowledgeRepository {
    async fn access(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
    ) -> Result<AssetAccess, IndexStoreError> {
        let live = self
            .find_document(document)
            .await
            .map_err(store_error)?
            .is_some_and(|found| found.trashed_at.is_none());
        if !live {
            return Ok(AssetAccess::None);
        }
        let level = self
            .find_document_level(document, caller)
            .await
            .map_err(store_error)?;
        Ok(match level {
            Some(KnowledgeLevel::Write | KnowledgeLevel::Manage) => AssetAccess::Write,
            Some(KnowledgeLevel::Read) => AssetAccess::Read,
            Some(KnowledgeLevel::NoAccess) | None => AssetAccess::None,
        })
    }

    async fn find(
        &self,
        asset: &KnowledgeAssetId,
    ) -> Result<Option<KnowledgeAsset>, IndexStoreError> {
        sqlx::query_as!(
            KnowledgeAsset,
            r#"SELECT id AS "id: KnowledgeAssetId", document_id AS "document: KnowledgeDocumentId",
                      name, mimetype, size_bytes, sha256, storage_ref,
                      created_by AS "created_by: UserId", created_at
                 FROM knowledge_assets WHERE id = $1 AND trashed_at IS NULL"#,
            asset as _
        )
        .fetch_optional(&*self.read)
        .await
        .map_err(store_error)
    }

    async fn find_by_hash(
        &self,
        document: Option<&KnowledgeDocumentId>,
        sha256: &str,
    ) -> Result<Option<KnowledgeAsset>, IndexStoreError> {
        sqlx::query_as!(
            KnowledgeAsset,
            r#"SELECT id AS "id: KnowledgeAssetId", document_id AS "document: KnowledgeDocumentId",
                      name, mimetype, size_bytes, sha256, storage_ref,
                      created_by AS "created_by: UserId", created_at
                 FROM knowledge_assets
                WHERE sha256 = $1
                  AND ($2::text IS NULL OR (document_id = $2 AND trashed_at IS NULL))
                ORDER BY created_at, id
                LIMIT 1"#,
            sha256,
            document as _
        )
        .fetch_optional(&*self.read)
        .await
        .map_err(store_error)
    }

    async fn insert(&self, asset: &NewKnowledgeAsset) -> Result<KnowledgeAsset, IndexStoreError> {
        let id = KnowledgeAssetId::generate();
        sqlx::query_as!(
            KnowledgeAsset,
            r#"INSERT INTO knowledge_assets
                      (id, document_id, name, mimetype, size_bytes, sha256, storage_ref, created_by)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
               RETURNING id AS "id: KnowledgeAssetId", document_id AS "document: KnowledgeDocumentId",
                         name, mimetype, size_bytes, sha256, storage_ref,
                         created_by AS "created_by: UserId", created_at"#,
            id as _,
            asset.document as _,
            asset.name,
            asset.mimetype,
            asset.size_bytes,
            asset.sha256,
            asset.storage_ref,
            asset.created_by as _
        )
        .fetch_one(&*self.write)
        .await
        .map_err(store_error)
    }

    async fn list(
        &self,
        document: &KnowledgeDocumentId,
    ) -> Result<Vec<KnowledgeAsset>, IndexStoreError> {
        sqlx::query_as!(
            KnowledgeAsset,
            r#"SELECT id AS "id: KnowledgeAssetId", document_id AS "document: KnowledgeDocumentId",
                      name, mimetype, size_bytes, sha256, storage_ref,
                      created_by AS "created_by: UserId", created_at
                 FROM knowledge_assets WHERE document_id = $1 AND trashed_at IS NULL
                ORDER BY created_at, id"#,
            document as _
        )
        .fetch_all(&*self.read)
        .await
        .map_err(store_error)
    }
}
