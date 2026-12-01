//! The Drive contract types the documents slice reports and accepts, as
//! binding types. Instants the Drive serves as text stay text.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_harness::client::documents::{BodyNode, CommentChange, DocumentBody};
use systemprompt_identifiers::{
    DocumentCommentId, DocumentFolderId, DocumentId, DocumentRevisionId, UserId,
};
use systemprompt_models::documents::client::{
    CommentRequest, DriveAnchor, DriveComment, DriveDetail, DriveDocument, DriveFolder,
    DrivePerson, DriveRevision, MentionOption,
};
use systemprompt_models::notifications::Attention;

#[uniffi::remote(Record)]
pub struct DriveDocument {
    pub id: DocumentId,
    pub folder_id: Option<DocumentFolderId>,
    pub name: String,
    pub format: String,
    pub mime_type: String,
    pub head_revision_id: DocumentRevisionId,
    pub template_id: Option<String>,
    pub owner_user_id: UserId,
    pub created_at: String,
    pub updated_at: String,
    pub size_bytes: Option<u64>,
    pub my_access: Option<String>,
}

#[uniffi::remote(Record)]
pub struct DriveFolder {
    pub id: DocumentFolderId,
    pub parent_id: Option<DocumentFolderId>,
    pub name: String,
    pub owner_user_id: UserId,
    pub agent_edit_policy: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[uniffi::remote(Record)]
pub struct DriveRevision {
    pub id: DocumentRevisionId,
    pub document_id: DocumentId,
    pub parent_revision_id: Option<DocumentRevisionId>,
    pub content_sha256: String,
    pub author_user_id: UserId,
    pub actor_kind: String,
    pub origin_kind: String,
    pub message: Option<String>,
    pub created_at: String,
}

#[uniffi::remote(Record)]
pub struct DriveDetail {
    pub document: DriveDocument,
    pub head: DriveRevision,
    pub my_access: String,
    pub folder_path: Option<String>,
}

#[uniffi::remote(Record)]
pub struct DriveAnchor {
    pub node: String,
    pub find: Option<String>,
}

#[uniffi::remote(Record)]
pub struct DriveComment {
    pub id: DocumentCommentId,
    pub anchor: Option<DriveAnchor>,
    pub author_user_id: UserId,
    pub author_name: Option<String>,
    pub body: String,
    pub parent_id: Option<DocumentCommentId>,
    pub created_at: String,
    pub resolved_at: Option<String>,
    pub resolved_by: Option<String>,
}

#[uniffi::remote(Record)]
pub struct DrivePerson {
    pub user_id: UserId,
    pub name: Option<String>,
    pub email: Option<String>,
    pub access: Option<String>,
}

#[uniffi::remote(Record)]
pub struct CommentChange {
    pub comment_id: DocumentCommentId,
    pub reopen: bool,
}

#[uniffi::remote(Record)]
pub struct BodyNode {
    pub node: String,
    pub text: String,
}

#[uniffi::remote(Record)]
pub struct DocumentBody {
    pub revision_id: DocumentRevisionId,
    pub format: String,
    pub nodes: Vec<BodyNode>,
}

#[uniffi::remote(Record)]
pub struct MentionOption {
    pub user_id: UserId,
    pub attention: Attention,
}

#[uniffi::remote(Record)]
pub struct CommentRequest {
    pub body: String,
    pub anchor: Option<DriveAnchor>,
    pub parent_id: Option<DocumentCommentId>,
    pub mention_options: Vec<MentionOption>,
}
