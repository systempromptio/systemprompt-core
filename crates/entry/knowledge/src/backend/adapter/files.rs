//! The files of documents, and the administrator's console and reindex.
//!
//! Listing a document's files needs read access to it and attaching one
//! needs write access; a file is opened whole or streamed, and a file a
//! verified signed link names is streamed without the access check. The console
//! and the reindex answer administrators only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{KnowledgeAssetId, KnowledgeDocumentId};
use systemprompt_knowledge::access::KnowledgeCaller;
use systemprompt_knowledge::assets::sniff::is_inline;
use systemprompt_knowledge::assets::store::KnowledgeAsset;
use systemprompt_models::knowledge::KnowledgeLevel;
use systemprompt_models::knowledge::exchange::{
    KnowledgeAssetList, KnowledgeAssetUploaded, KnowledgeAssetView, KnowledgeConsole,
    KnowledgeReindexQueued, KnowledgeVectorState,
};

use futures_util::StreamExt;
use systemprompt_knowledge::assets::service::ServedAsset;

use super::KnowledgeStoreBackend;
use crate::backend::{
    BoxedCause, KnowledgeAssetBytes, KnowledgeAssetStream, KnowledgeFailure, KnowledgeResult,
    KnowledgeUpload,
};

impl KnowledgeStoreBackend {
    pub(super) async fn document_assets(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
    ) -> KnowledgeResult<KnowledgeAssetList> {
        self.document_level(caller, document, KnowledgeLevel::Read)
            .await?;
        let assets = self.assets.list(caller, document).await?;
        Ok(KnowledgeAssetList {
            assets: assets.iter().map(view).collect(),
        })
    }

    pub(super) async fn attach(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
        upload: KnowledgeUpload,
    ) -> KnowledgeResult<KnowledgeAssetUploaded> {
        self.document_level(caller, document, KnowledgeLevel::Write)
            .await?;
        let uploaded = self
            .assets
            .upload(caller, document, &upload.name, &upload.bytes)
            .await?;
        Ok(KnowledgeAssetUploaded {
            asset: view(&uploaded.asset),
            deduplicated: uploaded.deduplicated,
        })
    }

    pub(super) async fn read_asset(
        &self,
        caller: &KnowledgeCaller,
        asset: &KnowledgeAssetId,
    ) -> KnowledgeResult<KnowledgeAssetBytes> {
        let read = self.assets.read_all(caller, asset).await?;
        Ok(KnowledgeAssetBytes {
            asset: view(&read.asset),
            bytes: read.bytes,
        })
    }

    pub(super) async fn stream_file(
        &self,
        caller: &KnowledgeCaller,
        asset: &KnowledgeAssetId,
    ) -> KnowledgeResult<KnowledgeAssetStream> {
        Ok(streamed(self.assets.open(caller, asset).await?))
    }

    pub(super) async fn linked_file(
        &self,
        asset: &KnowledgeAssetId,
    ) -> KnowledgeResult<KnowledgeAssetStream> {
        Ok(streamed(self.assets.open_linked(asset).await?))
    }

    pub(super) async fn figures(
        &self,
        caller: &KnowledgeCaller,
    ) -> KnowledgeResult<KnowledgeConsole> {
        if !caller.is_admin() {
            return Err(KnowledgeFailure::Forbidden);
        }
        let figures = self.repo.get_figures().await?;
        let vectors = if !self.searcher.has_embedder() {
            KnowledgeVectorState::NoEmbedder
        } else if self.repo.get_vectors_enabled().await? {
            KnowledgeVectorState::Available
        } else {
            KnowledgeVectorState::ExtensionMissing
        };
        Ok(KnowledgeConsole {
            spaces: figures.spaces,
            documents: figures.documents,
            variants: figures.variants,
            chunks: figures.chunks,
            assets: figures.assets,
            pending_index: figures.pending_index,
            failed_index: figures.failed_index,
            vectors,
            last_indexed_at: figures.last_indexed_at,
        })
    }

    pub(super) async fn queue_all(
        &self,
        caller: &KnowledgeCaller,
    ) -> KnowledgeResult<KnowledgeReindexQueued> {
        if !caller.is_admin() {
            return Err(KnowledgeFailure::Forbidden);
        }
        Ok(KnowledgeReindexQueued {
            queued: self.repo.requeue_all().await?,
        })
    }
}

fn streamed(served: ServedAsset) -> KnowledgeAssetStream {
    let body = served
        .read
        .body
        .map(|chunk| chunk.map_err(|error| -> BoxedCause { Box::new(error) }));
    KnowledgeAssetStream {
        asset: view(&served.asset),
        body: Box::pin(body),
    }
}

fn view(asset: &KnowledgeAsset) -> KnowledgeAssetView {
    KnowledgeAssetView {
        id: asset.id.clone(),
        document: asset.document.clone(),
        name: asset.name.clone(),
        mimetype: asset.mimetype.clone(),
        size_bytes: asset.size_bytes,
        sha256: asset.sha256.clone(),
        inline: is_inline(&asset.mimetype),
        created_by: asset.created_by.clone(),
        created_at: asset.created_at,
    }
}
