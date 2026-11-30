//! [`Document`]: one document with its body, its comment thread, the
//! people it shows named, and its comments resolved and reopened.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{DocumentCommentId, DocumentId, DocumentRevisionId};
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::documents::client::{
    CommentRequest, DriveComment, DriveDetail, DriveOutline, DrivePerson,
};

use super::{name, record};
use crate::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell};

/// A document's body: the head revision's outline, one node per block, in
/// order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentBody {
    pub revision_id: DocumentRevisionId,
    pub format: String,
    pub nodes: Vec<BodyNode>,
}

/// One block of a document's body; a comment anchors on `node`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyNode {
    pub node: String,
    pub text: String,
}

impl DocumentBody {
    fn of(outline: &DriveOutline) -> Self {
        Self {
            revision_id: outline.revision_id.clone(),
            format: outline.format.clone(),
            nodes: outline
                .nodes()
                .map(|line| BodyNode {
                    node: line.node.to_owned(),
                    text: line.text.to_owned(),
                })
                .collect(),
        }
    }
}

/// A comment being resolved or reopened, or one whose change failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentChange {
    pub comment_id: DocumentCommentId,
    pub reopen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentChangeFault {
    pub change: CommentChange,
    pub fault: Fault,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentState {
    pub phase: Phase,
    pub id: DocumentId,
    pub detail: Option<DriveDetail>,
    pub body: Option<DocumentBody>,
    pub body_fault: Option<Fault>,
    pub comments: Vec<DriveComment>,
    pub people: Vec<DrivePerson>,
    pub people_fault: Option<Fault>,
    pub commenting: bool,
    pub comment_fault: Option<Fault>,
    pub settling: Vec<CommentChange>,
    pub settle_fault: Option<CommentChangeFault>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentAction {
    Refresh,
    Comment(CommentRequest),
    Resolve(DocumentCommentId),
    Reopen(DocumentCommentId),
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
                body: None,
                body_fault: None,
                comments: Vec::new(),
                people: Vec::new(),
                people_fault: None,
                commenting: false,
                comment_fault: None,
                settling: Vec::new(),
                settle_fault: None,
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
            DocumentAction::Resolve(comment_id) => {
                self.settle(CommentChange {
                    comment_id,
                    reopen: false,
                })
                .await;
            },
            DocumentAction::Reopen(comment_id) => {
                self.settle(CommentChange {
                    comment_id,
                    reopen: true,
                })
                .await;
            },
        }
    }

    async fn settle(&self, change: CommentChange) {
        let mut send = false;
        self.cell.update(|state| {
            if !state
                .settling
                .iter()
                .any(|held| held.comment_id == change.comment_id)
            {
                state.settling.push(change.clone());
                send = true;
            }
        });
        if !send {
            return;
        }
        let id = self.state().id;
        let answer = self
            .context
            .phone()
            .settle_document_comment(&id, &change.comment_id, change.reopen)
            .await
            .map_err(|error| self.context.fault(&error));
        self.cell.update(|state| {
            state
                .settling
                .retain(|held| held.comment_id != change.comment_id);
            match answer {
                Ok(settled) => {
                    if let Some(held) = state.comments.iter_mut().find(|held| held.id == settled.id)
                    {
                        *held = settled;
                    }
                    state.settle_fault = None;
                },
                Err(fault) => {
                    state.settle_fault = Some(CommentChangeFault {
                        change: change.clone(),
                        fault,
                    });
                },
            }
        });
    }

    async fn refresh(&self) {
        let id = self.state().id;
        let phone = self.context.phone();
        let (detail, comments, outline) = tokio::join!(
            phone.read_document(&id),
            phone.list_document_comments(&id),
            phone.read_document_outline(&id)
        );
        match detail.and_then(|detail| comments.map(|comments| (detail, comments))) {
            Ok((detail, comments)) => {
                let now = self.context.now();
                let body = outline.map_err(|error| self.context.fault(&error));
                self.cell.update(|state| {
                    state.detail = Some(detail);
                    state.comments = comments.comments;
                    match body {
                        Ok(outline) => {
                            state.body = Some(DocumentBody::of(&outline));
                            state.body_fault = None;
                        },
                        Err(fault) => state.body_fault = Some(fault),
                    }
                    state.refreshed_at = Some(now);
                    state.phase = Phase::Content;
                });
                self.name_people().await;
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
            Ok(comment) => {
                self.cell.update(|state| {
                    state.commenting = false;
                    if !state.comments.iter().any(|held| held.id == comment.id) {
                        state.comments.push(comment);
                    }
                });
                self.name_people().await;
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell.update(|state| {
                    state.commenting = false;
                    state.comment_fault = Some(fault);
                });
            },
        }
    }

    async fn name_people(&self) {
        let state = self.state();
        let shown = state
            .detail
            .iter()
            .flat_map(|detail| [&detail.document.owner_user_id, &detail.head.author_user_id])
            .chain(state.comments.iter().map(|comment| &comment.author_user_id));
        let named = name(&self.context, &state.people, shown).await;
        self.cell
            .update(|state| record(&mut state.people, &mut state.people_fault, named));
    }
}
