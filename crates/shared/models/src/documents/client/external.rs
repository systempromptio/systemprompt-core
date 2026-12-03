//! A document's outside reach: public links and invites, each token answered
//! once, when made, and the listings of links, invites and grants.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use systemprompt_identifiers::{DocumentId, DocumentInviteId, PublicLinkId, UserId};

use super::access::DriveGrant;
use crate::documents::AccessLevel;

/// A public link; its token is only in the [`DrivePublicLinkMade`] answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrivePublicLink {
    pub id: PublicLinkId,
    pub document_id: DocumentId,
    pub has_password: bool,
    pub expires_at: String,
    #[serde(default)]
    pub revoked_at: Option<String>,
    pub created_by: UserId,
    pub created_at: String,
    pub open_count: i64,
    #[serde(default)]
    pub last_opened_at: Option<String>,
}

/// `201` of a public link: the link, its token and the path that opens it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrivePublicLinkMade {
    pub link: DrivePublicLink,
    pub token: String,
    pub path: String,
}

/// `GET /{id}/public-links`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrivePublicLinks {
    #[serde(default)]
    pub links: Vec<DrivePublicLink>,
}

/// An invite to an email address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveInvite {
    pub id: DocumentInviteId,
    pub document_id: DocumentId,
    pub email: String,
    pub level: AccessLevel,
    pub invited_by: UserId,
    pub created_at: String,
    pub expires_at: String,
    #[serde(default)]
    pub revoked_at: Option<String>,
    #[serde(default)]
    pub claimed_by_user_id: Option<UserId>,
    #[serde(default)]
    pub claimed_at: Option<String>,
}

/// `201` of an invite: the invite, its token and the path the invitee opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveInviteMade {
    pub invite: DriveInvite,
    pub token: String,
    pub path: String,
}

/// `GET /{id}/invites`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveInvites {
    #[serde(default)]
    pub invites: Vec<DriveInvite>,
}

/// `GET /{id}/grants`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveGrants {
    #[serde(default)]
    pub grants: Vec<DriveGrant>,
}

/// What a public link is made with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicLinkRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<u32>,
}

/// What an invite is made with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteRequest {
    pub email: String,
    pub level: AccessLevel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<u32>,
}
