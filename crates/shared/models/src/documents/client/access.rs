//! Sharing: grants, the access answer, access requests, and the agent caps of
//! a document or folder.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use systemprompt_identifiers::{DocumentAccessRequestId, DocumentFolderId, DocumentId, UserId};

use crate::documents::{AccessLevel, AccessRequestStatus};

/// The folder a grant is inherited from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InheritedFrom {
    pub folder_id: DocumentFolderId,
    pub name: String,
}

/// Who may see a document, at which level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveGrant {
    pub grant_id: String,
    pub subject_kind: String,
    pub subject_value: String,
    #[serde(default)]
    pub display_name: Option<String>,
    pub level: String,
    pub granted_by: String,
    pub granted_at: String,
    #[serde(default)]
    pub folder_id: Option<DocumentFolderId>,
    #[serde(default)]
    pub inherited_from: Option<InheritedFrom>,
}

/// The agent cap summary in an access answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessCap {
    pub cap: String,
    pub policy_cap: String,
    #[serde(default)]
    pub reason: Option<String>,
}

/// `GET /{id}/access`: the read side of sharing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveAccess {
    pub document_id: DocumentId,
    pub owner: String,
    pub my_access: String,
    #[serde(default)]
    pub grants: Vec<DriveGrant>,
    #[serde(default)]
    pub inherited: Vec<DriveGrant>,
    #[serde(default)]
    pub agent_cap: Option<AccessCap>,
    /// The open access requests, answered only to a caller holding `share`;
    /// empty from an instance that does not send them.
    #[serde(default)]
    pub requests: Vec<DriveAccessRequest>,
}

/// A request for access to a document, as the instance recorded it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveAccessRequest {
    pub request_id: DocumentAccessRequestId,
    pub document_id: DocumentId,
    pub requester_user_id: UserId,
    pub level: AccessLevel,
    #[serde(default)]
    pub message: Option<String>,
    pub status: AccessRequestStatus,
    #[serde(default)]
    pub decided_by: Option<UserId>,
    #[serde(default)]
    pub decided_at: Option<String>,
    pub requested_at: String,
}

/// Body of `POST /api/v1/documents/{id}/access-requests`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RequestAccessRequest {
    pub level: AccessLevel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// A grant the instance made or changed; its id is what revoking it takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveGrantMade {
    pub id: String,
    pub subject_kind: String,
    pub subject_value: String,
}

/// Where an agent cap comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapSource {
    pub kind: String,
    #[serde(default)]
    pub policy: Option<String>,
}

/// One reading of an agent cap (attended or unattended).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapReading {
    pub agent_cap: String,
    pub policy_cap: String,
    pub source: CapSource,
    #[serde(default)]
    pub reason: Option<String>,
}

/// What an agent may do on a document or folder: `none`, `read`, `suggest` or
/// `edit`. The harness signs in as an attended agent, so `attended.agent_cap`
/// applies to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveAgentCap {
    pub target_kind: String,
    pub target_id: String,
    #[serde(default, rename = "override")]
    pub override_cap: Option<String>,
    pub agent_cap: String,
    pub policy_cap: String,
    pub source: CapSource,
    #[serde(default)]
    pub reason: Option<String>,
    pub attended: CapReading,
    pub unattended: CapReading,
}

/// `/api/v1/document-folders/{id}/inherit`: whether a folder takes the
/// grants of the folders above it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderInherit {
    pub folder_id: DocumentFolderId,
    pub inherit_grants: bool,
}

/// Body of `PUT /api/v1/document-folders/{id}/inherit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderInheritRequest {
    pub inherit_grants: bool,
}

/// Body of `POST /api/v1/documents/{id}/grants`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShareRequest {
    pub subject_kind: String,
    pub subject_value: String,
    pub level: String,
}
