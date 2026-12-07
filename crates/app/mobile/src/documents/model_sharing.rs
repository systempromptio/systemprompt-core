//! The Drive contract types the managing, sharing and content calls answer
//! and accept, as binding types. Instants the Drive serves as text stay text.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_client::PageView;
use systemprompt_identifiers::{
    DocumentAccessRequestId, DocumentFolderId, DocumentId, DocumentInviteId, PublicLinkId, UserId,
};
use systemprompt_models::documents::client::{
    AccessCap, ContentFormat, DocumentBytes, DriveAccess, DriveAccessRequest, DriveCreated,
    DriveDocument, DriveGrant, DriveGrantMade, DriveInvite, DriveInviteMade, DrivePublicLink,
    DrivePublicLinkMade, DriveRevision, InheritedFrom, RenderedPage,
};
use systemprompt_models::documents::{AccessLevel, AccessRequestStatus};

#[uniffi::remote(Enum)]
pub enum AccessLevel {
    View,
    Comment,
    Edit,
    Share,
    Own,
}

#[uniffi::remote(Enum)]
pub enum AccessRequestStatus {
    Open,
    Granted,
    Declined,
}

#[uniffi::remote(Enum)]
pub enum ContentFormat {
    Stored,
    Pdf,
    Markdown,
    Docx,
}

#[uniffi::remote(Enum)]
pub enum PageView {
    Rendered,
    Preview,
}

#[uniffi::remote(Record)]
pub struct DriveCreated {
    pub document: DriveDocument,
    pub revision: DriveRevision,
}

#[uniffi::remote(Record)]
pub struct InheritedFrom {
    pub folder_id: DocumentFolderId,
    pub name: String,
}

#[uniffi::remote(Record)]
pub struct DriveGrant {
    pub grant_id: String,
    pub subject_kind: String,
    pub subject_value: String,
    pub display_name: Option<String>,
    pub level: String,
    pub granted_by: String,
    pub granted_at: String,
    pub folder_id: Option<DocumentFolderId>,
    pub inherited_from: Option<InheritedFrom>,
}

#[uniffi::remote(Record)]
pub struct AccessCap {
    pub cap: String,
    pub policy_cap: String,
    pub reason: Option<String>,
}

#[uniffi::remote(Record)]
pub struct DriveAccess {
    pub document_id: DocumentId,
    pub owner: String,
    pub my_access: String,
    pub grants: Vec<DriveGrant>,
    pub inherited: Vec<DriveGrant>,
    pub agent_cap: Option<AccessCap>,
    pub requests: Vec<DriveAccessRequest>,
}

#[uniffi::remote(Record)]
pub struct DriveAccessRequest {
    pub request_id: DocumentAccessRequestId,
    pub document_id: DocumentId,
    pub requester_user_id: UserId,
    pub level: AccessLevel,
    pub message: Option<String>,
    pub status: AccessRequestStatus,
    pub decided_by: Option<UserId>,
    pub decided_at: Option<String>,
    pub requested_at: String,
}

#[uniffi::remote(Record)]
pub struct DriveGrantMade {
    pub id: String,
    pub subject_kind: String,
    pub subject_value: String,
}

#[uniffi::remote(Record)]
pub struct DrivePublicLink {
    pub id: PublicLinkId,
    pub document_id: DocumentId,
    pub has_password: bool,
    pub expires_at: String,
    pub revoked_at: Option<String>,
    pub created_by: UserId,
    pub created_at: String,
    pub open_count: i64,
    pub last_opened_at: Option<String>,
}

#[uniffi::remote(Record)]
pub struct DrivePublicLinkMade {
    pub link: DrivePublicLink,
    pub token: String,
    pub path: String,
}

#[uniffi::remote(Record)]
pub struct DriveInvite {
    pub id: DocumentInviteId,
    pub document_id: DocumentId,
    pub email: String,
    pub level: AccessLevel,
    pub invited_by: UserId,
    pub created_at: String,
    pub expires_at: String,
    pub revoked_at: Option<String>,
    pub claimed_by_user_id: Option<UserId>,
    pub claimed_at: Option<String>,
}

#[uniffi::remote(Record)]
pub struct DriveInviteMade {
    pub invite: DriveInvite,
    pub token: String,
    pub path: String,
}

#[uniffi::remote(Record)]
pub struct DocumentBytes {
    pub bytes: Vec<u8>,
    pub content_type: Option<String>,
    pub revision: Option<String>,
    pub sha256: Option<String>,
}

#[uniffi::remote(Record)]
pub struct RenderedPage {
    pub html: String,
    pub content_security_policy: Option<String>,
    pub revision: Option<String>,
    pub sha256: Option<String>,
}
