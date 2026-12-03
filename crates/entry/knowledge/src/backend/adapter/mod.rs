//! [`KnowledgeStoreBackend`]: the knowledge port over the `systemprompt-knowledge` services.
//!
//! Every operation resolves its caller first: the user and the roles their
//! token carries. Core keeps no groups of users, so a caller holds none and a
//! group grant reaches nobody until core gains them. Each operation then asks
//! the access closure for the level it needs: a document or space the caller
//! cannot read is reported missing, so its existence does not leak, and one
//! they read but may not change is refused. The console and the reindex are
//! for administrators. An answer is written through the writer the
//! [`AnswerWriters`] give the asking user, chosen per request.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod access;
mod documents;
mod files;
mod levels;
mod retrieval;
mod tree;

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_identifiers::{KnowledgeAssetId, KnowledgeDocumentId, KnowledgeSpaceId};
use systemprompt_knowledge::KnowledgeRepository;
use systemprompt_knowledge::answer::service::AnswerWriters;
use systemprompt_knowledge::assets::service::AssetService;
use systemprompt_knowledge::search::service::Searcher;
use systemprompt_models::knowledge::exchange::{
    KnowledgeAnswer, KnowledgeAssetList, KnowledgeAssetUploaded, KnowledgeConsole, KnowledgeCreate,
    KnowledgeDocumentRead, KnowledgePerson, KnowledgeQuestion, KnowledgeReindexQueued,
    KnowledgeSave, KnowledgeSearchQuery, KnowledgeSearchResults, KnowledgeTree,
    KnowledgeVariantSummary,
};
use systemprompt_models::knowledge::{
    KnowledgeAccessPanel, KnowledgeDocument, KnowledgeDocumentMove, KnowledgeGrantChange,
    KnowledgeInheritChange, KnowledgeRevision, KnowledgeSpace, KnowledgeSpaceEdit,
    KnowledgeVariant, NewKnowledgeSpace,
};
use systemprompt_users::UserRepository;

pub use levels::knowledge_caller;
pub use retrieval::NoAnswerModel;

use super::{
    KnowledgeAssetBytes, KnowledgeAssetStream, KnowledgeBackend, KnowledgeRequestCaller,
    KnowledgeResult, KnowledgeTarget, KnowledgeUpload,
};

/// The knowledge base over its repository, search, answers and files.
#[derive(Debug, Clone)]
pub struct KnowledgeStoreBackend {
    repo: KnowledgeRepository,
    searcher: Searcher,
    answers: Option<Arc<dyn AnswerWriters>>,
    assets: AssetService,
    users: UserRepository,
}

impl KnowledgeStoreBackend {
    #[must_use]
    pub fn new(
        repo: KnowledgeRepository,
        searcher: Searcher,
        answers: Option<Arc<dyn AnswerWriters>>,
        assets: AssetService,
        users: UserRepository,
    ) -> Self {
        Self {
            repo,
            searcher,
            answers,
            assets,
            users,
        }
    }
}

#[async_trait]
impl KnowledgeBackend for KnowledgeStoreBackend {
    async fn tree(
        &self,
        caller: &KnowledgeRequestCaller,
        lang: Option<&str>,
    ) -> KnowledgeResult<KnowledgeTree> {
        self.read_tree(&knowledge_caller(caller), lang).await
    }

    async fn create_space(
        &self,
        caller: &KnowledgeRequestCaller,
        space: &NewKnowledgeSpace,
    ) -> KnowledgeResult<KnowledgeSpace> {
        Ok(self.repo.insert_space(space, &caller.user_id).await?)
    }

    async fn edit_space(
        &self,
        caller: &KnowledgeRequestCaller,
        space: &KnowledgeSpaceId,
        edit: &KnowledgeSpaceEdit,
    ) -> KnowledgeResult<KnowledgeSpace> {
        self.change_space(&knowledge_caller(caller), space, edit)
            .await
    }

    async fn create_document(
        &self,
        caller: &KnowledgeRequestCaller,
        create: &KnowledgeCreate,
    ) -> KnowledgeResult<KnowledgeDocumentRead> {
        self.add_document(&knowledge_caller(caller), create).await
    }

    async fn read_document(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        lang: Option<&str>,
    ) -> KnowledgeResult<KnowledgeDocumentRead> {
        self.open_document(&knowledge_caller(caller), document, lang)
            .await
    }

    async fn list_variants(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
    ) -> KnowledgeResult<Vec<KnowledgeVariantSummary>> {
        self.variant_summaries(&knowledge_caller(caller), document)
            .await
    }

    async fn save_variant(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        lang: &str,
        save: &KnowledgeSave,
    ) -> KnowledgeResult<KnowledgeVariant> {
        self.write_variant(&knowledge_caller(caller), document, lang, save)
            .await
    }

    async fn list_revisions(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        lang: &str,
    ) -> KnowledgeResult<Vec<KnowledgeRevision>> {
        self.revisions(&knowledge_caller(caller), document, lang)
            .await
    }

    async fn move_document(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        to: &KnowledgeDocumentMove,
    ) -> KnowledgeResult<KnowledgeDocument> {
        self.relocate(&knowledge_caller(caller), document, to).await
    }

    async fn trash_document(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
    ) -> KnowledgeResult<KnowledgeDocument> {
        self.set_trashed(&knowledge_caller(caller), document, true)
            .await
    }

    async fn restore_document(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
    ) -> KnowledgeResult<KnowledgeDocument> {
        self.set_trashed(&knowledge_caller(caller), document, false)
            .await
    }

    async fn access(
        &self,
        caller: &KnowledgeRequestCaller,
        target: &KnowledgeTarget,
    ) -> KnowledgeResult<KnowledgeAccessPanel> {
        self.panel(&knowledge_caller(caller), target).await
    }

    async fn set_grants(
        &self,
        caller: &KnowledgeRequestCaller,
        target: &KnowledgeTarget,
        grants: &[KnowledgeGrantChange],
    ) -> KnowledgeResult<KnowledgeAccessPanel> {
        self.change_grants(&knowledge_caller(caller), target, grants)
            .await
    }

    async fn set_inherit(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        change: KnowledgeInheritChange,
    ) -> KnowledgeResult<KnowledgeAccessPanel> {
        self.change_inherit(&knowledge_caller(caller), document, change)
            .await
    }

    async fn people(
        &self,
        _caller: &KnowledgeRequestCaller,
        query: &str,
        limit: Option<u32>,
    ) -> KnowledgeResult<Vec<KnowledgePerson>> {
        self.find_people(query, limit).await
    }

    async fn search(
        &self,
        caller: &KnowledgeRequestCaller,
        query: &KnowledgeSearchQuery,
    ) -> KnowledgeResult<KnowledgeSearchResults> {
        self.run_search(&knowledge_caller(caller), query).await
    }

    async fn answer(
        &self,
        caller: &KnowledgeRequestCaller,
        question: &KnowledgeQuestion,
    ) -> KnowledgeResult<KnowledgeAnswer> {
        self.run_answer(&knowledge_caller(caller), question).await
    }

    async fn list_assets(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
    ) -> KnowledgeResult<KnowledgeAssetList> {
        self.document_assets(&knowledge_caller(caller), document)
            .await
    }

    async fn upload_asset(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        upload: KnowledgeUpload,
    ) -> KnowledgeResult<KnowledgeAssetUploaded> {
        self.attach(&knowledge_caller(caller), document, upload)
            .await
    }

    async fn open_asset(
        &self,
        caller: &KnowledgeRequestCaller,
        asset: &KnowledgeAssetId,
    ) -> KnowledgeResult<KnowledgeAssetBytes> {
        self.read_asset(&knowledge_caller(caller), asset).await
    }

    async fn stream_asset(
        &self,
        caller: &KnowledgeRequestCaller,
        asset: &KnowledgeAssetId,
    ) -> KnowledgeResult<KnowledgeAssetStream> {
        self.stream_file(&knowledge_caller(caller), asset).await
    }

    async fn open_linked_asset(
        &self,
        asset: &KnowledgeAssetId,
    ) -> KnowledgeResult<KnowledgeAssetStream> {
        self.linked_file(asset).await
    }

    async fn console(&self, caller: &KnowledgeRequestCaller) -> KnowledgeResult<KnowledgeConsole> {
        self.figures(&knowledge_caller(caller)).await
    }

    async fn reindex(
        &self,
        caller: &KnowledgeRequestCaller,
    ) -> KnowledgeResult<KnowledgeReindexQueued> {
        self.queue_all(&knowledge_caller(caller)).await
    }
}
