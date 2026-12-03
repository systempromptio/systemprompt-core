//! The port the knowledge routes and tools call.
//!
//! [`KnowledgeBackend`] is every operation of the knowledge base as the
//! signed-in caller asks it, over the wire types of
//! `systemprompt_models::knowledge`; each one authorizes itself against the
//! caller. [`KnowledgeStoreBackend`] implements it over the
//! `systemprompt-knowledge` services (the `adapter` feature), and tests
//! swap a fake in. [`KnowledgeFailure`] is how an operation is refused or
//! fails, mapped once onto HTTP statuses and once onto tool errors. A file is
//! read whole ([`KnowledgeAssetBytes`]) or streamed
//! ([`KnowledgeAssetStream`]); a file a verified signed link names is opened
//! without the caller's access check, which the link's signer already passed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "adapter")]
mod adapter;
mod failure;
#[cfg(feature = "adapter")]
mod mapping;

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_identifiers::{KnowledgeAssetId, KnowledgeDocumentId, KnowledgeSpaceId, UserId};

use systemprompt_models::knowledge::exchange::{
    KnowledgeAnswer, KnowledgeAssetList, KnowledgeAssetUploaded, KnowledgeAssetView,
    KnowledgeConsole, KnowledgeCreate, KnowledgeDocumentRead, KnowledgePerson, KnowledgeQuestion,
    KnowledgeReindexQueued, KnowledgeSave, KnowledgeSearchQuery, KnowledgeSearchResults,
    KnowledgeTree, KnowledgeVariantSummary,
};
use systemprompt_models::knowledge::{
    KnowledgeAccessPanel, KnowledgeDocument, KnowledgeDocumentMove, KnowledgeGrantChange,
    KnowledgeInheritChange, KnowledgeRevision, KnowledgeSpace, KnowledgeSpaceEdit,
    KnowledgeVariant, NewKnowledgeSpace,
};

#[cfg(feature = "adapter")]
pub use adapter::{KnowledgeStoreBackend, NoAnswerModel, knowledge_caller};
pub use failure::{BoxedCause, KnowledgeFailure};
pub use systemprompt_models::knowledge::exchange::KnowledgeTarget;

pub type KnowledgeResult<T> = Result<T, KnowledgeFailure>;

pub type DynKnowledgeBackend = Arc<dyn KnowledgeBackend>;

/// Who asks: the signed-in user and the roles their token carries.
///
/// The backend may read the caller's current roles again; these are what the
/// request was verified with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeRequestCaller {
    pub user_id: UserId,
    pub roles: Vec<String>,
}

impl KnowledgeRequestCaller {
    #[must_use]
    pub const fn new(user_id: UserId, roles: Vec<String>) -> Self {
        Self { user_id, roles }
    }
}

/// A file's row and its bytes, as served to a reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeAssetBytes {
    pub asset: KnowledgeAssetView,
    pub bytes: Vec<u8>,
}

/// A file's bytes as they come, chunk by chunk.
pub type KnowledgeByteStream =
    std::pin::Pin<Box<dyn futures_util::Stream<Item = Result<bytes::Bytes, BoxedCause>> + Send>>;

/// A file opened for streaming: its row and its bytes as they come.
pub struct KnowledgeAssetStream {
    pub asset: KnowledgeAssetView,
    pub body: KnowledgeByteStream,
}

impl std::fmt::Debug for KnowledgeAssetStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KnowledgeAssetStream")
            .field("asset", &self.asset)
            .finish_non_exhaustive()
    }
}

impl KnowledgeAssetStream {
    #[must_use]
    pub fn whole(file: KnowledgeAssetBytes) -> Self {
        let chunk: Result<bytes::Bytes, BoxedCause> = Ok(bytes::Bytes::from(file.bytes));
        Self {
            asset: file.asset,
            body: Box::pin(futures_util::stream::iter([chunk])),
        }
    }
}

/// A file to attach: its name and bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeUpload {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Every knowledge operation, as the caller asks it; held as `dyn`, hence
/// `#[async_trait]`.
#[async_trait]
pub trait KnowledgeBackend: Send + Sync + std::fmt::Debug {
    async fn tree(
        &self,
        caller: &KnowledgeRequestCaller,
        lang: Option<&str>,
    ) -> KnowledgeResult<KnowledgeTree>;

    async fn create_space(
        &self,
        caller: &KnowledgeRequestCaller,
        space: &NewKnowledgeSpace,
    ) -> KnowledgeResult<KnowledgeSpace>;

    async fn edit_space(
        &self,
        caller: &KnowledgeRequestCaller,
        space: &KnowledgeSpaceId,
        edit: &KnowledgeSpaceEdit,
    ) -> KnowledgeResult<KnowledgeSpace>;

    async fn create_document(
        &self,
        caller: &KnowledgeRequestCaller,
        create: &KnowledgeCreate,
    ) -> KnowledgeResult<KnowledgeDocumentRead>;

    async fn read_document(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        lang: Option<&str>,
    ) -> KnowledgeResult<KnowledgeDocumentRead>;

    async fn list_variants(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
    ) -> KnowledgeResult<Vec<KnowledgeVariantSummary>>;

    async fn save_variant(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        lang: &str,
        save: &KnowledgeSave,
    ) -> KnowledgeResult<KnowledgeVariant>;

    async fn list_revisions(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        lang: &str,
    ) -> KnowledgeResult<Vec<KnowledgeRevision>>;

    async fn move_document(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        to: &KnowledgeDocumentMove,
    ) -> KnowledgeResult<KnowledgeDocument>;

    async fn trash_document(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
    ) -> KnowledgeResult<KnowledgeDocument>;

    async fn restore_document(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
    ) -> KnowledgeResult<KnowledgeDocument>;

    async fn access(
        &self,
        caller: &KnowledgeRequestCaller,
        target: &KnowledgeTarget,
    ) -> KnowledgeResult<KnowledgeAccessPanel>;

    async fn set_grants(
        &self,
        caller: &KnowledgeRequestCaller,
        target: &KnowledgeTarget,
        grants: &[KnowledgeGrantChange],
    ) -> KnowledgeResult<KnowledgeAccessPanel>;

    async fn set_inherit(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        change: KnowledgeInheritChange,
    ) -> KnowledgeResult<KnowledgeAccessPanel>;

    async fn people(
        &self,
        caller: &KnowledgeRequestCaller,
        query: &str,
        limit: Option<u32>,
    ) -> KnowledgeResult<Vec<KnowledgePerson>>;

    async fn search(
        &self,
        caller: &KnowledgeRequestCaller,
        query: &KnowledgeSearchQuery,
    ) -> KnowledgeResult<KnowledgeSearchResults>;

    async fn answer(
        &self,
        caller: &KnowledgeRequestCaller,
        question: &KnowledgeQuestion,
    ) -> KnowledgeResult<KnowledgeAnswer>;

    async fn list_assets(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
    ) -> KnowledgeResult<KnowledgeAssetList>;

    async fn upload_asset(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        upload: KnowledgeUpload,
    ) -> KnowledgeResult<KnowledgeAssetUploaded>;

    async fn open_asset(
        &self,
        caller: &KnowledgeRequestCaller,
        asset: &KnowledgeAssetId,
    ) -> KnowledgeResult<KnowledgeAssetBytes>;

    async fn stream_asset(
        &self,
        caller: &KnowledgeRequestCaller,
        asset: &KnowledgeAssetId,
    ) -> KnowledgeResult<KnowledgeAssetStream> {
        Ok(KnowledgeAssetStream::whole(
            self.open_asset(caller, asset).await?,
        ))
    }

    async fn open_linked_asset(
        &self,
        _asset: &KnowledgeAssetId,
    ) -> KnowledgeResult<KnowledgeAssetStream> {
        Err(KnowledgeFailure::NotFound)
    }

    async fn console(&self, caller: &KnowledgeRequestCaller) -> KnowledgeResult<KnowledgeConsole>;

    async fn reindex(
        &self,
        caller: &KnowledgeRequestCaller,
    ) -> KnowledgeResult<KnowledgeReindexQueued>;
}
