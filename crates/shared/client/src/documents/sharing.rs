//! Who reaches a document: its access answer and grants, sharing it and
//! revoking a grant, asking for access and granting or declining a request, its
//! public links and invites (each token answered once, when made), and the
//! people a caller can share with or mention.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_identifiers::{
    DocumentAccessRequestId, DocumentId, DocumentInviteId, PublicLinkId,
};
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::client::{
    DriveAccess, DriveAccessRequest, DriveGrantMade, DriveGrants, DriveInviteMade, DriveInvites,
    DrivePeople, DrivePublicLinkMade, DrivePublicLinks, InviteRequest, PublicLinkRequest,
    RequestAccessRequest, ShareRequest,
};

use super::{DOCUMENT_ID, LIMIT, QUERY};
use crate::phone::{PhoneClient, PhoneResult};

const GRANT_ID: &str = "grant_id";
const LINK_ID: &str = "link_id";
const INVITE_ID: &str = "invite_id";
const REQUEST_ID: &str = "request_id";

impl PhoneClient {
    pub async fn read_document_access(&self, id: &DocumentId) -> PhoneResult<DriveAccess> {
        let url = self.url(
            ApiPaths::DOCUMENT_ACCESS_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn list_document_grants(&self, id: &DocumentId) -> PhoneResult<DriveGrants> {
        let url = self.url(
            ApiPaths::DOCUMENT_GRANTS_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn share_document(
        &self,
        id: &DocumentId,
        request: &ShareRequest,
    ) -> PhoneResult<DriveGrantMade> {
        let url = self.url(
            ApiPaths::DOCUMENT_GRANTS_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    pub async fn revoke_document_grant(&self, id: &DocumentId, grant_id: &str) -> PhoneResult<()> {
        let url = self.url(
            ApiPaths::DOCUMENT_GRANTS_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call_empty(
            self.request(Method::DELETE, url)
                .query(&[(GRANT_ID, grant_id)]),
        )
        .await
    }

    pub async fn request_document_access(
        &self,
        id: &DocumentId,
        request: &RequestAccessRequest,
    ) -> PhoneResult<DriveAccessRequest> {
        let url = self.url(
            ApiPaths::DOCUMENT_ACCESS_REQUESTS_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    pub async fn list_document_access_requests(
        &self,
        id: &DocumentId,
    ) -> PhoneResult<Vec<DriveAccessRequest>> {
        let access = self.read_document_access(id).await?;
        Ok(access.requests)
    }

    pub async fn grant_document_access_request(
        &self,
        id: &DocumentId,
        request: &DocumentAccessRequestId,
    ) -> PhoneResult<DriveAccessRequest> {
        let url = self.url(
            ApiPaths::DOCUMENT_ACCESS_REQUEST_GRANT_ROUTE,
            &[(DOCUMENT_ID, id.as_str()), (REQUEST_ID, request.as_str())],
        )?;
        self.call(self.request(Method::POST, url)).await
    }

    pub async fn decline_document_access_request(
        &self,
        id: &DocumentId,
        request: &DocumentAccessRequestId,
    ) -> PhoneResult<DriveAccessRequest> {
        let url = self.url(
            ApiPaths::DOCUMENT_ACCESS_REQUEST_DECLINE_ROUTE,
            &[(DOCUMENT_ID, id.as_str()), (REQUEST_ID, request.as_str())],
        )?;
        self.call(self.request(Method::POST, url)).await
    }

    pub async fn list_document_public_links(
        &self,
        id: &DocumentId,
    ) -> PhoneResult<DrivePublicLinks> {
        let url = self.url(
            ApiPaths::DOCUMENT_PUBLIC_LINKS_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn create_document_public_link(
        &self,
        id: &DocumentId,
        request: &PublicLinkRequest,
    ) -> PhoneResult<DrivePublicLinkMade> {
        let url = self.url(
            ApiPaths::DOCUMENT_PUBLIC_LINKS_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    pub async fn revoke_document_public_link(
        &self,
        id: &DocumentId,
        link: &PublicLinkId,
    ) -> PhoneResult<()> {
        let url = self.url(
            ApiPaths::DOCUMENT_PUBLIC_LINK_ROUTE,
            &[(DOCUMENT_ID, id.as_str()), (LINK_ID, link.as_str())],
        )?;
        self.call_empty(self.request(Method::DELETE, url)).await
    }

    pub async fn list_document_invites(&self, id: &DocumentId) -> PhoneResult<DriveInvites> {
        let url = self.url(
            ApiPaths::DOCUMENT_INVITES_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn create_document_invite(
        &self,
        id: &DocumentId,
        request: &InviteRequest,
    ) -> PhoneResult<DriveInviteMade> {
        let url = self.url(
            ApiPaths::DOCUMENT_INVITES_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    pub async fn revoke_document_invite(
        &self,
        id: &DocumentId,
        invite: &DocumentInviteId,
    ) -> PhoneResult<()> {
        let url = self.url(
            ApiPaths::DOCUMENT_INVITE_ROUTE,
            &[(DOCUMENT_ID, id.as_str()), (INVITE_ID, invite.as_str())],
        )?;
        self.call_empty(self.request(Method::DELETE, url)).await
    }

    pub async fn find_document_people(
        &self,
        query: &str,
        limit: Option<u32>,
        document: Option<&DocumentId>,
    ) -> PhoneResult<DrivePeople> {
        let url = self.url(ApiPaths::DOCUMENT_PEOPLE, &[])?;
        let limit = limit.map(|limit| limit.to_string());
        let pairs: Vec<(&str, &str)> = [
            Some((QUERY, query)),
            limit.as_deref().map(|limit| (LIMIT, limit)),
            document.map(|document| (DOCUMENT_ID, document.as_str())),
        ]
        .into_iter()
        .flatten()
        .collect();
        self.call(self.request(Method::GET, url).query(&pairs))
            .await
    }
}
