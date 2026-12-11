//! The documents slice: the caller's documents and folders, matched by name,
//! inside a folder and page by page ([`DocumentList`]), and one document with
//! its body and comment thread ([`DocumentView`]). A comment is sent once
//! while one is in flight; a reply names its parent. Both snapshots carry
//! `people`, the owners and authors they show as the instance names them.
//!
//! The list shows one [`DocumentScope`] at a time. [`Documents`] also manages
//! the Drive (`manage`), shares a document (`sharing`) and reads its content
//! for a viewer (`content`): each of those calls answers once, with what the
//! instance recorded. The edits a phone sends as the person (`person`) go
//! through the held UI session instead of the device's credential.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod content;
mod manage;
pub(crate) mod mine;
mod model;
mod model_sharing;
mod person;
mod person_share;
mod proposals;
mod scope;
mod sharing;

pub use content::RestoredRevision;
pub use manage::DocumentUpload;
pub use person::{PersonEdit, PersonEditAnswer, PersonEditStepUp};
pub use scope::DocumentScope;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_harness::client::core::ClientContext;
use systemprompt_harness::client::core::features::DOCUMENTS;
use systemprompt_harness::client::documents::{
    CommentChange, CommentChangeFault, Document, DocumentAction, DocumentBody,
    DocumentList as ListMachine, DocumentListAction, DocumentListState, DocumentState,
};
use systemprompt_identifiers::{DocumentCommentId, DocumentFolderId, DocumentId};
use systemprompt_models::documents::client::{
    CommentRequest, DriveComment, DriveDetail, DriveDocument, DriveFolder, DrivePerson,
};

use crate::app::App;
use crate::error::MobileError;
use crate::features::{self, FeatureFault, FeaturePhase, FeatureWatch};

/// The document list's state.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DocumentListSnapshot {
    pub phase: FeaturePhase,
    pub scope: Option<DocumentScope>,
    pub query: Option<String>,
    pub folder: Option<DocumentFolderId>,
    pub folders: Vec<DriveFolder>,
    pub documents: Vec<DriveDocument>,
    pub has_next_page: bool,
    pub people: Vec<DrivePerson>,
    pub people_fault: Option<FeatureFault>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// One document's state.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DocumentSnapshot {
    pub phase: FeaturePhase,
    pub id: DocumentId,
    pub detail: Option<DriveDetail>,
    pub body: Option<DocumentBody>,
    pub body_fault: Option<FeatureFault>,
    pub comments: Vec<DriveComment>,
    pub people: Vec<DrivePerson>,
    pub people_fault: Option<FeatureFault>,
    pub commenting: bool,
    pub comment_fault: Option<FeatureFault>,
    pub settling: Vec<CommentChange>,
    pub settle_fault: Option<CommentSettleFault>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// The last resolve or reopen that failed, naming the comment, and why.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CommentSettleFault {
    pub change: CommentChange,
    pub fault: FeatureFault,
}

/// Told every state the document list reports, on a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait DocumentListListener: Send + Sync {
    fn changed(&self, state: DocumentListSnapshot);
}

/// Told every state a document reports, on a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait DocumentListener: Send + Sync {
    fn changed(&self, state: DocumentSnapshot);
}

/// Told the bytes of an upload the instance has stored, after each part, on
/// a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait UploadProgressListener: Send + Sync {
    fn sent(&self, sent_bytes: u64, total_bytes: u64);
}

/// The documents slice of the signed-in session.
#[derive(Debug, uniffi::Object)]
pub struct Documents {
    context: ClientContext,
}

/// The caller's documents and folders.
#[derive(Debug, uniffi::Object)]
pub struct DocumentList {
    machine: ListMachine,
}

/// One document and its comment thread.
#[derive(Debug, uniffi::Object)]
pub struct DocumentView {
    machine: Document,
}

#[uniffi::export]
impl App {
    pub fn documents(&self) -> Result<Arc<Documents>, MobileError> {
        let (_signed_in, context) = features::admitted(self, DOCUMENTS)?;
        Ok(Arc::new(Documents { context }))
    }
}

#[uniffi::export]
impl Documents {
    pub fn list(&self) -> Result<Arc<DocumentList>, MobileError> {
        let machine =
            ListMachine::new(features::live(&self.context)?).map_err(features::not_admitted)?;
        Ok(Arc::new(DocumentList { machine }))
    }

    pub fn open(&self, id: DocumentId) -> Result<Arc<DocumentView>, MobileError> {
        let machine =
            Document::new(features::live(&self.context)?, id).map_err(features::not_admitted)?;
        Ok(Arc::new(DocumentView { machine }))
    }
}

impl DocumentList {
    fn act(&self, action: DocumentListAction) -> impl Future<Output = Result<(), MobileError>> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await })
    }
}

#[uniffi::export]
impl DocumentList {
    pub fn state(&self) -> DocumentListSnapshot {
        list_snapshot(&self.machine.state())
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn DocumentListListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(self.machine.cell().clone(), list_snapshot, move |state| {
            listener.changed(state);
        })
        .await
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        self.act(DocumentListAction::Refresh).await
    }

    pub async fn show(&self, scope: Option<DocumentScope>) -> Result<(), MobileError> {
        self.act(DocumentListAction::Scope(scope.map(Into::into)))
            .await
    }

    pub async fn search(&self, query: Option<String>) -> Result<(), MobileError> {
        self.act(DocumentListAction::Search(query)).await
    }

    pub async fn open_folder(&self, folder: Option<DocumentFolderId>) -> Result<(), MobileError> {
        self.act(DocumentListAction::OpenFolder(folder)).await
    }

    pub async fn next_page(&self) -> Result<(), MobileError> {
        self.act(DocumentListAction::NextPage).await
    }
}

impl DocumentView {
    fn act(&self, action: DocumentAction) -> impl Future<Output = Result<(), MobileError>> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await })
    }
}

#[uniffi::export]
impl DocumentView {
    pub fn state(&self) -> DocumentSnapshot {
        document_snapshot(&self.machine.state())
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn DocumentListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(
            self.machine.cell().clone(),
            document_snapshot,
            move |state| {
                listener.changed(state);
            },
        )
        .await
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        self.act(DocumentAction::Refresh).await
    }

    pub async fn comment(&self, request: CommentRequest) -> Result<(), MobileError> {
        self.act(DocumentAction::Comment(request)).await
    }

    pub async fn resolve_comment(&self, comment: DocumentCommentId) -> Result<(), MobileError> {
        self.act(DocumentAction::Resolve(comment)).await
    }

    pub async fn reopen_comment(&self, comment: DocumentCommentId) -> Result<(), MobileError> {
        self.act(DocumentAction::Reopen(comment)).await
    }
}

fn list_snapshot(state: &DocumentListState) -> DocumentListSnapshot {
    DocumentListSnapshot {
        phase: features::phase(&state.phase),
        scope: state.scope.as_ref().and_then(scope::shown),
        query: state.query.clone(),
        folder: state.folder.clone(),
        folders: state.folders.clone(),
        documents: state.documents.clone(),
        has_next_page: state.next_cursor.is_some(),
        people: state.people.clone(),
        people_fault: state.people_fault.as_ref().map(features::fault),
        refreshed_at: state.refreshed_at,
    }
}

fn document_snapshot(state: &DocumentState) -> DocumentSnapshot {
    DocumentSnapshot {
        phase: features::phase(&state.phase),
        id: state.id.clone(),
        detail: state.detail.clone(),
        body: state.body.clone(),
        body_fault: state.body_fault.as_ref().map(features::fault),
        comments: state.comments.clone(),
        people: state.people.clone(),
        people_fault: state.people_fault.as_ref().map(features::fault),
        commenting: state.commenting,
        comment_fault: state.comment_fault.as_ref().map(features::fault),
        settling: state.settling.clone(),
        settle_fault: state.settle_fault.as_ref().map(settle_fault),
        refreshed_at: state.refreshed_at,
    }
}

fn settle_fault(failed: &CommentChangeFault) -> CommentSettleFault {
    CommentSettleFault {
        change: failed.change.clone(),
        fault: features::fault(&failed.fault),
    }
}
