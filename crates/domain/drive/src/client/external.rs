//! A document's outside reach and the people around it: public links and
//! invites (each token answered once, when made), the grant list, the people
//! a caller can mention or share with, reopening a comment, replying to one
//! and the documents a conversation touched.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{
    ContextId, DocumentCommentId, DocumentId, DocumentInviteId, PublicLinkId, UserId,
};
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::AccessLevel;
use systemprompt_models::documents::client::{
    CommentRequest, DriveComment, DriveGrant, DriveListing, DrivePeople, DrivePerson,
};

use super::{DriveClient, EmptyBody, LIST_BODY, READ_BODY};
use crate::error::DriveError;
use crate::http::Call;

const LINKS: &str = "GET /api/v1/documents/{id}/public-links";
const CREATE_LINK: &str = "POST /api/v1/documents/{id}/public-links";
const REVOKE_LINK: &str = "DELETE /api/v1/documents/{id}/public-links/{link}";
const INVITES: &str = "GET /api/v1/documents/{id}/invites";
const CREATE_INVITE: &str = "POST /api/v1/documents/{id}/invites";
const REVOKE_INVITE: &str = "DELETE /api/v1/documents/{id}/invites/{invite}";
const GRANTS: &str = "GET /api/v1/documents/{id}/grants";
const PEOPLE: &str = "GET /api/v1/documents/people";
const REOPEN: &str = "POST /api/v1/documents/{id}/comments/{comment}/reopen";
const BY_CONTEXT: &str = "GET /api/v1/documents?scope=context";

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

/// What a public link is made with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PublicLinkRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days: Option<u32>,
}

/// What an invite is made with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InviteRequest {
    pub email: String,
    pub level: AccessLevel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days: Option<u32>,
}

#[derive(Deserialize)]
struct Links {
    links: Vec<DrivePublicLink>,
}

#[derive(Deserialize)]
struct Invites {
    invites: Vec<DriveInvite>,
}

#[derive(Deserialize)]
struct Grants {
    grants: Vec<DriveGrant>,
}

impl DriveClient {
    pub async fn public_links(&self, id: &DocumentId) -> Result<Vec<DrivePublicLink>, DriveError> {
        let call = Call::new(Method::GET, self.document_url(id, &["public-links"])?, LINKS);
        let answer: Links = self.json(call, &[200]).await?;
        Ok(answer.links)
    }

    pub async fn create_public_link(
        &self,
        id: &DocumentId,
        request: &PublicLinkRequest,
    ) -> Result<DrivePublicLinkMade, DriveError> {
        let url = self.document_url(id, &["public-links"])?;
        let call = Call::new(Method::POST, url, CREATE_LINK).json(request)?;
        self.json(call, &[201]).await
    }

    pub async fn revoke_public_link(
        &self,
        id: &DocumentId,
        link: &PublicLinkId,
    ) -> Result<(), DriveError> {
        let link = link.to_string();
        let url = self.document_url(id, &["public-links", link.as_str()])?;
        self.answer(Call::new(Method::DELETE, url, REVOKE_LINK), &[204])
            .await
            .map(|_| ())
    }

    pub async fn invites(&self, id: &DocumentId) -> Result<Vec<DriveInvite>, DriveError> {
        let call = Call::new(Method::GET, self.document_url(id, &["invites"])?, INVITES);
        let answer: Invites = self.json(call, &[200]).await?;
        Ok(answer.invites)
    }

    pub async fn create_invite(
        &self,
        id: &DocumentId,
        request: &InviteRequest,
    ) -> Result<DriveInviteMade, DriveError> {
        let url = self.document_url(id, &["invites"])?;
        let call = Call::new(Method::POST, url, CREATE_INVITE).json(request)?;
        self.json(call, &[201]).await
    }

    pub async fn revoke_invite(
        &self,
        id: &DocumentId,
        invite: &DocumentInviteId,
    ) -> Result<(), DriveError> {
        let invite = invite.to_string();
        let url = self.document_url(id, &["invites", invite.as_str()])?;
        self.answer(Call::new(Method::DELETE, url, REVOKE_INVITE), &[204])
            .await
            .map(|_| ())
    }

    pub async fn grants(&self, id: &DocumentId) -> Result<Vec<DriveGrant>, DriveError> {
        let call = Call::new(Method::GET, self.document_url(id, &["grants"])?, GRANTS);
        let answer: Grants = self.json(call, &[200]).await?;
        Ok(answer.grants)
    }

    pub async fn find_people(
        &self,
        query: &str,
        limit: Option<usize>,
        document: Option<&DocumentId>,
    ) -> Result<Vec<DrivePerson>, DriveError> {
        let mut url = self.url(ApiPaths::DOCUMENTS, &["people"])?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("query", query);
            if let Some(limit) = limit {
                pairs.append_pair("limit", &limit.to_string());
            }
            if let Some(document) = document {
                pairs.append_pair("document_id", document.as_ref());
            }
        }
        self.people_at(url).await
    }

    pub async fn people(
        &self,
        users: &[UserId],
        document: Option<&DocumentId>,
    ) -> Result<Vec<DrivePerson>, DriveError> {
        if users.is_empty() {
            return Ok(Vec::new());
        }
        let ids = users.iter().map(UserId::as_str).collect::<Vec<_>>().join(",");
        let mut url = self.url(ApiPaths::DOCUMENTS, &["people"])?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("ids", &ids);
            if let Some(document) = document {
                pairs.append_pair("document_id", document.as_ref());
            }
        }
        self.people_at(url).await
    }

    async fn people_at(&self, url: url::Url) -> Result<Vec<DrivePerson>, DriveError> {
        let call =
            Call::new(Method::GET, url, PEOPLE).limits(crate::http::DEFAULT_TIMEOUT, READ_BODY);
        let answer: DrivePeople = self.json(call, &[200]).await?;
        Ok(answer.people)
    }

    pub async fn reply(
        &self,
        id: &DocumentId,
        parent: &DocumentCommentId,
        body: &str,
        context_id: Option<&ContextId>,
    ) -> Result<DriveComment, DriveError> {
        let request = CommentRequest {
            body: body.to_owned(),
            anchor: None,
            parent_id: Some(parent.clone()),
            mention_options: Vec::new(),
        };
        self.create_comment(id, &request, context_id).await
    }

    pub async fn reopen_comment(
        &self,
        id: &DocumentId,
        comment: &DocumentCommentId,
    ) -> Result<DriveComment, DriveError> {
        let comment = comment.to_string();
        let url = self.document_url(id, &["comments", comment.as_str(), "reopen"])?;
        let call = Call::new(Method::POST, url, REOPEN).json(&EmptyBody {})?;
        self.json(call, &[200]).await
    }

    pub async fn conversation_documents(
        &self,
        context_id: &ContextId,
        cursor: Option<&str>,
    ) -> Result<DriveListing, DriveError> {
        let mut url = self.url(ApiPaths::DOCUMENTS, &[])?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("scope", "context");
            pairs.append_pair("context_id", context_id.as_str());
            if let Some(cursor) = cursor {
                pairs.append_pair("cursor", cursor);
            }
        }
        let call = Call::new(Method::GET, url, BY_CONTEXT)
            .limits(crate::http::DEFAULT_TIMEOUT, LIST_BODY);
        self.json(call, &[200]).await
    }
}
