//! Documents: the listing (by name, inside a folder, page by page), one
//! document, its body as the node outline, its comments, the people the Drive
//! names, resolving or reopening a comment (answered as the instance
//! recorded it), and an attachment upload: opening it, sending its parts and
//! completing it into a blob.
//!
//! A part (numbered from 1) is exactly the bytes `DriveUpload::part_range`
//! names, and sending one again replaces it. Completion is refused while a
//! part is missing or when the joined parts do not hash to the declared
//! SHA-256.
//!
//! An attachment is checked against the instance's [`AttachmentLimits`]
//! before any request is made: one the limits do not admit, or any attachment
//! on an instance that names no limits, is refused here with
//! [`LimitRefusal`] carrying the limit, and nothing reaches the instance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_identifiers::{
    DocumentCommentId, DocumentFolderId, DocumentId, DocumentUploadId, UserId,
};
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::documents::client::{
    CommentRequest, DriveBlob, DriveComment, DriveComments, DriveDetail, DriveListing,
    DriveOutline, DrivePeople, DriveScope, DriveUpload, DriveUploadPart, OpenUploadRequest,
};

use crate::phone::{LimitRefusal, PhoneClient, PhoneError, PhoneResult};

mod content;
mod import;
mod lifecycle;
mod live;
mod mine;
mod proposals;
mod sharing;

pub use content::PageView;
pub use import::DocumentImport;
pub use live::DocumentLiveStream;
pub use mine::PersonDocumentStream;

const DOCUMENT_ID: &str = "document_id";
const SCOPE: &str = "scope";
const CONTEXT_ID: &str = "context_id";
const QUERY: &str = "query";
const FOLDER: &str = "folder";
const CURSOR: &str = "cursor";
const VIEW: &str = "view";
const OUTLINE: &str = "outline";
const IDS: &str = "ids";
const COMMENT_ID: &str = "comment_id";
const LIMIT: &str = "limit";
const UPLOAD_ID: &str = "upload_id";
const PART: &str = "part";

/// Which page of which listing [`PhoneClient::list_documents`] reads.
///
/// The documents of `scope` (the instance's own listing when absent)
/// matching `query` inside `folder` (the top level when absent), from `cursor`
/// (a listing's `next_cursor`) or from the first page, at most `limit` of them
/// (the instance's page when absent).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DocumentListing<'a> {
    pub scope: Option<&'a DriveScope>,
    pub query: Option<&'a str>,
    pub folder: Option<&'a DocumentFolderId>,
    pub cursor: Option<&'a str>,
    pub limit: Option<u32>,
}

impl PhoneClient {
    pub async fn list_documents(&self, listing: &DocumentListing<'_>) -> PhoneResult<DriveListing> {
        let url = self.url(ApiPaths::DOCUMENTS, &[])?;
        let limit = listing.limit.map(|limit| limit.to_string());
        let pairs: Vec<(&str, &str)> = [
            listing.scope.map(|scope| (SCOPE, scope.as_str())),
            listing
                .scope
                .and_then(DriveScope::context_id)
                .map(|context| (CONTEXT_ID, context.as_str())),
            listing.query.map(|text| (QUERY, text)),
            listing.folder.map(|folder| (FOLDER, folder.as_str())),
            listing.cursor.map(|cursor| (CURSOR, cursor)),
            limit.as_deref().map(|limit| (LIMIT, limit)),
        ]
        .into_iter()
        .flatten()
        .collect();
        self.call(self.request(Method::GET, url).query(&pairs))
            .await
    }

    pub async fn settle_document_comment(
        &self,
        id: &DocumentId,
        comment: &DocumentCommentId,
        reopen: bool,
    ) -> PhoneResult<DriveComment> {
        let route = if reopen {
            ApiPaths::DOCUMENT_COMMENT_REOPEN_ROUTE
        } else {
            ApiPaths::DOCUMENT_COMMENT_RESOLVE_ROUTE
        };
        let url = self.url(
            route,
            &[(DOCUMENT_ID, id.as_str()), (COMMENT_ID, comment.as_str())],
        )?;
        self.call(self.request(Method::POST, url)).await
    }

    pub async fn read_document_outline(&self, id: &DocumentId) -> PhoneResult<DriveOutline> {
        let url = self.url(ApiPaths::DOCUMENT_READ_ROUTE, &[(DOCUMENT_ID, id.as_str())])?;
        self.call(self.request(Method::GET, url).query(&[(VIEW, OUTLINE)]))
            .await
    }

    pub async fn document_people(&self, ids: &[UserId]) -> PhoneResult<DrivePeople> {
        let url = self.url(ApiPaths::DOCUMENT_PEOPLE, &[])?;
        let named = ids.iter().map(UserId::as_str).collect::<Vec<_>>().join(",");
        self.call(
            self.request(Method::GET, url)
                .query(&[(IDS, named.as_str())]),
        )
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
        self.open_upload(request).await
    }

    pub async fn open_upload(&self, request: &OpenUploadRequest) -> PhoneResult<DriveUpload> {
        let url = self.url(ApiPaths::UPLOADS, &[])?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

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
