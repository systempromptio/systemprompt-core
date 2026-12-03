//! What the assets keep in the database, as a port the knowledge repository
//! implements.
//!
//! A row names a document, the file name, the type read from the bytes, the
//! size, the SHA-256 and the reference of the bytes in core's file storage. The
//! same bytes attached to the same document twice are one row
//! ([`AssetStore::find_by_hash`]), and the same bytes on two documents share
//! one stored object. Who may read or attach is the knowledge access rules'
//! decision ([`AssetAccess`]). Held as `dyn`, hence `#[async_trait]`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use systemprompt_identifiers::{KnowledgeAssetId, KnowledgeDocumentId, UserId};

use crate::access::KnowledgeCaller;
use crate::ingest::store::IndexStoreError;

/// A file of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeAsset {
    pub id: KnowledgeAssetId,
    pub document: KnowledgeDocumentId,
    pub name: String,
    pub mimetype: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub storage_ref: String,
    pub created_by: UserId,
    pub created_at: DateTime<Utc>,
}

/// A file about to be recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewKnowledgeAsset {
    pub document: KnowledgeDocumentId,
    pub name: String,
    pub mimetype: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub storage_ref: String,
    pub created_by: UserId,
}

/// What a person may do with a document's files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetAccess {
    None,
    Read,
    Write,
}

/// The assets' view of the knowledge repository and its access rules; held as
/// `dyn`, hence `#[async_trait]`.
#[async_trait]
pub trait AssetStore: Send + Sync {
    async fn access(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
    ) -> Result<AssetAccess, IndexStoreError>;

    async fn find(
        &self,
        asset: &KnowledgeAssetId,
    ) -> Result<Option<KnowledgeAsset>, IndexStoreError>;

    async fn find_by_hash(
        &self,
        document: Option<&KnowledgeDocumentId>,
        sha256: &str,
    ) -> Result<Option<KnowledgeAsset>, IndexStoreError>;

    async fn insert(&self, asset: &NewKnowledgeAsset) -> Result<KnowledgeAsset, IndexStoreError>;

    async fn list(
        &self,
        document: &KnowledgeDocumentId,
    ) -> Result<Vec<KnowledgeAsset>, IndexStoreError>;
}
