//! Documents: the listing, one document, its comments, and opening an
//! attachment upload.
//!
//! An attachment is checked against the instance's [`AttachmentLimits`]
//! before any request is made: one the limits do not admit, or any attachment
//! on an instance that names no limits, is refused here with
//! [`LimitRefusal`] carrying the limit, and nothing reaches the instance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_identifiers::DocumentId;
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::documents::client::{
    CommentRequest, DriveComment, DriveComments, DriveDetail, DriveListing, DriveUpload,
    OpenUploadRequest,
};

use crate::phone::{LimitRefusal, PhoneClient, PhoneError, PhoneResult};

const DOCUMENT_ID: &str = "document_id";
const QUERY: &str = "query";

impl PhoneClient {
    /// The caller's documents, matched by name when `query` is given.
    pub async fn list_documents(&self, query: Option<&str>) -> PhoneResult<DriveListing> {
        let url = self.url(ApiPaths::DOCUMENTS, &[])?;
        let pairs: Vec<(&str, &str)> = query.map(|text| (QUERY, text)).into_iter().collect();
        self.call(self.request(Method::GET, url).query(&pairs))
            .await
    }

    pub async fn read_document(&self, id: &DocumentId) -> PhoneResult<DriveDetail> {
        let url = self.url(ApiPaths::DOCUMENT_ROUTE, &[(DOCUMENT_ID, id.as_str())])?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn list_document_comments(&self, id: &DocumentId) -> PhoneResult<DriveComments> {
        let url = self.url(
            ApiPaths::DOCUMENT_COMMENTS_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::GET, url)).await
    }

    /// Adds a comment, or a reply when `request.parent_id` names one.
    pub async fn add_document_comment(
        &self,
        id: &DocumentId,
        request: &CommentRequest,
    ) -> PhoneResult<DriveComment> {
        let url = self.url(
            ApiPaths::DOCUMENT_COMMENTS_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    /// Opens an upload for one attachment, after checking it against
    /// `limits` (the discovery document's `clients.attachments`). A
    /// refusal makes no request.
    pub async fn open_attachment_upload(
        &self,
        limits: Option<&AttachmentLimits>,
        request: &OpenUploadRequest,
    ) -> PhoneResult<DriveUpload> {
        admit(limits, request)?;
        let url = self.url(ApiPaths::UPLOADS, &[])?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }
}

/// The check an attachment passes before any request is made.
pub fn admit(limits: Option<&AttachmentLimits>, request: &OpenUploadRequest) -> PhoneResult<()> {
    let limits = limits.ok_or(PhoneError::LimitRefused(LimitRefusal::AttachmentsDisabled))?;
    if limits.admits(&request.mime, request.size) {
        Ok(())
    } else {
        Err(PhoneError::LimitRefused(LimitRefusal::Attachment {
            mime: request.mime.clone(),
            size: request.size,
            limits: limits.clone(),
        }))
    }
}
