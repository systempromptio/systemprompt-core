//! Documents: the listing, one document, its comments, and an attachment
//! upload: opening it, sending its parts and completing it into a blob.
//!
//! An attachment is checked against the instance's [`AttachmentLimits`]
//! before any request is made: one the limits do not admit, or any attachment
//! on an instance that names no limits, is refused here with
//! [`LimitRefusal`] carrying the limit, and nothing reaches the instance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_identifiers::{DocumentId, DocumentUploadId};
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::documents::client::{
    CommentRequest, DriveBlob, DriveComment, DriveComments, DriveDetail, DriveListing, DriveUpload,
    DriveUploadPart, OpenUploadRequest,
};

use crate::phone::{LimitRefusal, PhoneClient, PhoneError, PhoneResult};

const DOCUMENT_ID: &str = "document_id";
const QUERY: &str = "query";
const UPLOAD_ID: &str = "upload_id";
const PART: &str = "part";

impl PhoneClient {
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

    /// Sends part `part` (numbered from 1) of an open upload: exactly the
    /// bytes [`DriveUpload::part_range`] names. Sending a part again
    /// replaces it.
    pub async fn put_attachment_part(
        &self,
        upload_id: &DocumentUploadId,
        part: u32,
        bytes: Vec<u8>,
    ) -> PhoneResult<DriveUploadPart> {
        let number = part.to_string();
        let url = self.url(
            ApiPaths::UPLOAD_PART_ROUTE,
            &[(UPLOAD_ID, upload_id.as_str()), (PART, &number)],
        )?;
        self.call(self.request(Method::PUT, url).body(bytes)).await
    }

    /// Completes an upload whose every part is stored into its blob; the
    /// instance refuses while a part is missing or when the joined parts do
    /// not hash to the declared SHA-256.
    pub async fn complete_attachment_upload(
        &self,
        upload_id: &DocumentUploadId,
    ) -> PhoneResult<DriveBlob> {
        let url = self.url(
            ApiPaths::UPLOAD_COMPLETE_ROUTE,
            &[(UPLOAD_ID, upload_id.as_str())],
        )?;
        self.call(self.request(Method::POST, url)).await
    }
}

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
