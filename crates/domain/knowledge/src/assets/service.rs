//! Attaching files to documents and serving them, over core's file storage.
//!
//! An upload needs write access to its document and passes the [`super::limits`]
//! before anything is stored. Its type is read from its bytes. The same bytes on
//! the same document return the row already there; the same bytes on another
//! document reuse the stored object, so each distinct file is stored once. A
//! read needs read access to the document the file belongs to, and a file the
//! reader may not see is reported missing, so its existence does not leak.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;
use std::sync::Arc;

use systemprompt_identifiers::{KnowledgeAssetId, KnowledgeDocumentId, UserId};
use systemprompt_traits::storage::{FileStorage, FileStorageError, StoredFileId, StoredFileRead};

use super::limits::{AssetLimits, AssetRefusal};
use super::sniff::{detect, is_inline, refine};
use super::store::{AssetAccess, AssetStore, KnowledgeAsset, NewKnowledgeAsset};
use crate::ingest::hash::sha256_hex;
use crate::ingest::store::IndexStoreError;

pub const STORAGE_PREFIX: &str = "knowledge";

/// Why an asset operation failed.
#[derive(Debug, thiserror::Error)]
pub enum AssetError {
    #[error("no such file")]
    NotFound,
    #[error("you may not attach files to this document")]
    Forbidden,
    #[error(transparent)]
    Refused(#[from] AssetRefusal),
    #[error(transparent)]
    Store(#[from] IndexStoreError),
    #[error("the file storage failed")]
    Storage(#[from] FileStorageError),
}

/// An upload's row, and whether the same bytes were already attached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uploaded {
    pub asset: KnowledgeAsset,
    pub deduplicated: bool,
}

/// A file opened for a reader, with whether it may be shown inside a page.
#[derive(Debug)]
pub struct ServedAsset {
    pub asset: KnowledgeAsset,
    pub inline: bool,
    pub read: StoredFileRead,
}

/// The files of the knowledge base.
#[derive(Clone)]
pub struct AssetService {
    store: Arc<dyn AssetStore>,
    storage: Arc<dyn FileStorage>,
    limits: AssetLimits,
}

impl std::fmt::Debug for AssetService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AssetService")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl AssetService {
    pub fn new(
        store: Arc<dyn AssetStore>,
        storage: Arc<dyn FileStorage>,
        limits: AssetLimits,
    ) -> Self {
        Self {
            store,
            storage,
            limits,
        }
    }

    pub const fn limits(&self) -> AssetLimits {
        self.limits
    }

    pub async fn upload(
        &self,
        user: &UserId,
        document: &KnowledgeDocumentId,
        name: &str,
        bytes: &[u8],
    ) -> Result<Uploaded, AssetError> {
        if self.store.access(user, document).await? != AssetAccess::Write {
            return Err(AssetError::Forbidden);
        }
        self.limits.check(name, bytes.len() as u64)?;
        let sha256 = sha256_hex(bytes);
        if let Some(asset) = self.store.find_by_hash(Some(document), &sha256).await? {
            return Ok(Uploaded {
                asset,
                deduplicated: true,
            });
        }
        let storage_ref = match self.store.find_by_hash(None, &sha256).await? {
            Some(existing) => existing.storage_ref,
            None => self.storage.store(&storage_path(&sha256), bytes).await?.0,
        };
        let asset = self
            .store
            .insert(&NewKnowledgeAsset {
                document: document.clone(),
                name: name.trim().to_owned(),
                mimetype: refine(detect(bytes), name),
                size_bytes: i64::try_from(bytes.len()).unwrap_or(i64::MAX),
                sha256,
                storage_ref,
                created_by: user.clone(),
            })
            .await?;
        Ok(Uploaded {
            asset,
            deduplicated: false,
        })
    }

    pub async fn open(
        &self,
        user: &UserId,
        asset: &KnowledgeAssetId,
    ) -> Result<ServedAsset, AssetError> {
        let Some(asset) = self.store.find(asset).await? else {
            return Err(AssetError::NotFound);
        };
        if self.store.access(user, &asset.document).await? == AssetAccess::None {
            return Err(AssetError::NotFound);
        }
        let read = self
            .storage
            .open(&StoredFileId::new(asset.storage_ref.clone()), None)
            .await?;
        Ok(ServedAsset {
            inline: is_inline(&asset.mimetype),
            asset,
            read,
        })
    }
}

pub fn storage_path(sha256: &str) -> PathBuf {
    let shard = sha256.get(..2).unwrap_or("00");
    PathBuf::from(STORAGE_PREFIX).join(shard).join(sha256)
}
