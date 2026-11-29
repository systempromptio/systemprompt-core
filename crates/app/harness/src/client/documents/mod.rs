//! Documents: the caller's documents, matched by name ([`DocumentList`]),
//! and one document with its comment thread ([`Document`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::DocumentId;
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::documents::client::{
    CommentRequest, DriveComment, DriveDetail, DriveDocument, DriveFolder,
};

use crate::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentListState {
    pub phase: Phase,
    pub query: Option<String>,
    pub folders: Vec<DriveFolder>,
    pub documents: Vec<DriveDocument>,
    pub next_cursor: Option<String>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentListAction {
    Refresh,
    Search(Option<String>),
}

#[derive(Debug, Clone)]
pub struct DocumentList {
    cell: StateCell<DocumentListState>,
    context: ClientContext,
}

impl DocumentList {
    pub fn new(context: &ClientContext) -> Result<Self, NotAdmitted> {
        context.require(PhoneFeature::Documents)?;
        Ok(Self {
            cell: StateCell::new(DocumentListState {
                phase: Phase::Loading,
                query: None,
                folders: Vec::new(),
                documents: Vec::new(),
                next_cursor: None,
                refreshed_at: None,
            }),
            context: context.clone(),
        })
    }

    #[must_use]
    pub fn state(&self) -> DocumentListState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<DocumentListState> {
        &self.cell
    }

    pub async fn act(&self, action: DocumentListAction) {
        if self.context.is_revoked() {
            return self
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        if let DocumentListAction::Search(query) = action {
            self.cell.update(|state| {
                state.query = query.filter(|text| !text.trim().is_empty());
                state.refreshed_at = None;
                state.phase = Phase::Loading;
            });
        }
        let query = self.state().query;
        match self.context.phone().list_documents(query.as_deref()).await {
            Ok(listing) => {
                let now = self.context.now();
                self.cell.update(|state| {
                    if state.query != query {
                        return;
                    }
                    state.phase =
                        Phase::loaded(!listing.documents.is_empty() || !listing.folders.is_empty());
                    state.folders = listing.folders;
                    state.documents = listing.documents;
                    state.next_cursor = listing.next_cursor;
                    state.refreshed_at = Some(now);
                });
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell
                    .update(|state| state.phase = Phase::failed(fault, state.refreshed_at));
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentState {
    pub phase: Phase,
    pub id: DocumentId,
    pub detail: Option<DriveDetail>,
    pub comments: Vec<DriveComment>,
    pub commenting: bool,
    pub comment_fault: Option<Fault>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentAction {
    Refresh,
    Comment(CommentRequest),
}

#[derive(Debug, Clone)]
pub struct Document {
    cell: StateCell<DocumentState>,
    context: ClientContext,
}

impl Document {
    pub fn new(context: &ClientContext, id: DocumentId) -> Result<Self, NotAdmitted> {
        context.require(PhoneFeature::Documents)?;
        Ok(Self {
            cell: StateCell::new(DocumentState {
                phase: Phase::Loading,
                id,
                detail: None,
                comments: Vec::new(),
                commenting: false,
                comment_fault: None,
                refreshed_at: None,
            }),
            context: context.clone(),
        })
    }

    #[must_use]
    pub fn state(&self) -> DocumentState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<DocumentState> {
        &self.cell
    }

    pub async fn act(&self, action: DocumentAction) {
        if self.context.is_revoked() {
            return self
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            DocumentAction::Refresh => self.refresh().await,
            DocumentAction::Comment(request) => self.comment(&request).await,
        }
    }

    async fn refresh(&self) {
        let id = self.state().id;
        let phone = self.context.phone();
        let (detail, comments) =
            tokio::join!(phone.read_document(&id), phone.list_document_comments(&id));
        match detail.and_then(|detail| comments.map(|comments| (detail, comments))) {
            Ok((detail, comments)) => {
                let now = self.context.now();
                self.cell.update(|state| {
                    state.detail = Some(detail);
                    state.comments = comments.comments;
                    state.refreshed_at = Some(now);
                    state.phase = Phase::Content;
                });
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell
                    .update(|state| state.phase = Phase::failed(fault, state.refreshed_at));
            },
        }
    }

    async fn comment(&self, request: &CommentRequest) {
        let mut send = false;
        self.cell.update(|state| {
            if !state.commenting {
                state.commenting = true;
                state.comment_fault = None;
                send = true;
            }
        });
        if !send {
            return;
        }
        let id = self.state().id;
        match self
            .context
            .phone()
            .add_document_comment(&id, request)
            .await
        {
            Ok(comment) => self.cell.update(|state| {
                state.commenting = false;
                if !state.comments.iter().any(|held| held.id == comment.id) {
                    state.comments.push(comment);
                }
            }),
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell.update(|state| {
                    state.commenting = false;
                    state.comment_fault = Some(fault);
                });
            },
        }
    }
}
