//! Who reaches a document: its access and grants, sharing it with a subject and
//! revoking a grant, asking for access and granting or declining a request, its
//! public links and invites, and the people the caller can share with or
//! mention.
//!
//! A link's or an invite's token is answered once, by the call that made it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{
    DocumentAccessRequestId, DocumentId, DocumentInviteId, PublicLinkId,
};
use systemprompt_models::documents::AccessLevel;
use systemprompt_models::documents::client::{
    DriveAccess, DriveAccessRequest, DriveGrant, DriveGrantMade, DriveInvite, DriveInviteMade,
    DrivePerson, DrivePublicLink, DrivePublicLinkMade, InviteRequest, PublicLinkRequest,
    RequestAccessRequest, ShareRequest,
};

use super::Documents;
use crate::error::MobileError;
use crate::features;

const PEOPLE_FOUND: u32 = 20;

#[uniffi::export]
impl Documents {
    pub async fn access(&self, id: DocumentId) -> Result<DriveAccess, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().read_document_access(&id).await
        })
        .await
    }

    pub async fn grants(&self, id: DocumentId) -> Result<Vec<DriveGrant>, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            let listed = context.phone().list_document_grants(&id).await;
            listed.map(|listed| listed.grants)
        })
        .await
    }

    pub async fn share(
        &self,
        id: DocumentId,
        subject_kind: String,
        subject_value: String,
        level: AccessLevel,
    ) -> Result<DriveGrantMade, MobileError> {
        let request = ShareRequest {
            subject_kind,
            subject_value,
            level: level.as_str().to_owned(),
        };
        features::call(self.context.clone(), move |context| async move {
            context.phone().share_document(&id, &request).await
        })
        .await
    }

    pub async fn revoke(&self, id: DocumentId, grant_id: String) -> Result<(), MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().revoke_document_grant(&id, &grant_id).await
        })
        .await
    }

    pub async fn request_access(
        &self,
        id: DocumentId,
        level: AccessLevel,
        message: Option<String>,
    ) -> Result<DriveAccessRequest, MobileError> {
        let request = RequestAccessRequest { level, message };
        features::call(self.context.clone(), move |context| async move {
            context.phone().request_document_access(&id, &request).await
        })
        .await
    }

    pub async fn access_requests(
        &self,
        id: DocumentId,
    ) -> Result<Vec<DriveAccessRequest>, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().list_document_access_requests(&id).await
        })
        .await
    }

    pub async fn grant_access_request(
        &self,
        id: DocumentId,
        request: DocumentAccessRequestId,
    ) -> Result<DriveAccessRequest, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context
                .phone()
                .grant_document_access_request(&id, &request)
                .await
        })
        .await
    }

    pub async fn decline_access_request(
        &self,
        id: DocumentId,
        request: DocumentAccessRequestId,
    ) -> Result<DriveAccessRequest, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context
                .phone()
                .decline_document_access_request(&id, &request)
                .await
        })
        .await
    }

    pub async fn public_links(&self, id: DocumentId) -> Result<Vec<DrivePublicLink>, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            let listed = context.phone().list_document_public_links(&id).await;
            listed.map(|listed| listed.links)
        })
        .await
    }

    pub async fn create_public_link(
        &self,
        id: DocumentId,
        password: Option<String>,
        days: Option<u32>,
    ) -> Result<DrivePublicLinkMade, MobileError> {
        let request = PublicLinkRequest { password, days };
        features::call(self.context.clone(), move |context| async move {
            context
                .phone()
                .create_document_public_link(&id, &request)
                .await
        })
        .await
    }

    pub async fn revoke_public_link(
        &self,
        id: DocumentId,
        link: PublicLinkId,
    ) -> Result<(), MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context
                .phone()
                .revoke_document_public_link(&id, &link)
                .await
        })
        .await
    }

    pub async fn invites(&self, id: DocumentId) -> Result<Vec<DriveInvite>, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            let listed = context.phone().list_document_invites(&id).await;
            listed.map(|listed| listed.invites)
        })
        .await
    }

    pub async fn invite(
        &self,
        id: DocumentId,
        email: String,
        level: AccessLevel,
        days: Option<u32>,
    ) -> Result<DriveInviteMade, MobileError> {
        let request = InviteRequest { email, level, days };
        features::call(self.context.clone(), move |context| async move {
            context.phone().create_document_invite(&id, &request).await
        })
        .await
    }

    pub async fn revoke_invite(
        &self,
        id: DocumentId,
        invite: DocumentInviteId,
    ) -> Result<(), MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().revoke_document_invite(&id, &invite).await
        })
        .await
    }

    pub async fn find_people(
        &self,
        query: String,
        document: Option<DocumentId>,
    ) -> Result<Vec<DrivePerson>, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            let found = context
                .phone()
                .find_document_people(&query, Some(PEOPLE_FOUND), document.as_ref())
                .await;
            found.map(|found| found.people)
        })
        .await
    }
}
