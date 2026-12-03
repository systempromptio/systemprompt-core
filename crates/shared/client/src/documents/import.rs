//! Bringing a file into the Drive: its content goes up as a resumable upload,
//! part by part, and the blob it completes into is imported as a document.
//!
//! [`PhoneClient::put_upload_parts`] sends every part of an open upload in
//! order and tells the caller the bytes stored after each; a caller that
//! answers `false` stops the upload after the part in flight.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use reqwest::Method;
use systemprompt_identifiers::DocumentFolderId;
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::client::{
    DriveCreated, DriveUpload, ImportBlobRequest, OpenUploadRequest,
};
use systemprompt_models::documents::content_hash;

use crate::phone::{PhoneClient, PhoneResult};

/// A file to make a document of: its name, type and content, and the folder
/// to put it in (the top level when absent).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DocumentImport<'a> {
    pub name: &'a str,
    pub mime: &'a str,
    pub content: &'a [u8],
    pub folder: Option<&'a DocumentFolderId>,
}

impl fmt::Debug for DocumentImport<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DocumentImport")
            .field("name", &self.name)
            .field("mime", &self.mime)
            .field("bytes", &self.content.len())
            .field("folder", &self.folder)
            .finish()
    }
}

impl PhoneClient {
    pub async fn put_upload_parts(
        &self,
        upload: &DriveUpload,
        body: &[u8],
        mut stored: impl FnMut(u64) -> bool + Send,
    ) -> PhoneResult<bool> {
        for part in 1..=upload.part_count {
            let Some(range) = upload.part_range(part) else {
                break;
            };
            let bytes = usize::try_from(range.start)
                .ok()
                .zip(usize::try_from(range.end).ok())
                .and_then(|(start, end)| body.get(start..end))
                .unwrap_or_default();
            self.put_attachment_part(&upload.upload_id, part, bytes.to_vec())
                .await?;
            if !stored(range.end) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub async fn import_document_blob(
        &self,
        request: &ImportBlobRequest,
    ) -> PhoneResult<DriveCreated> {
        let url = self.url(ApiPaths::DOCUMENT_IMPORT, &[])?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    pub async fn import_document(&self, file: &DocumentImport<'_>) -> PhoneResult<DriveCreated> {
        let upload = self
            .open_upload(&OpenUploadRequest {
                name: file.name.to_owned(),
                mime: file.mime.to_owned(),
                size: u64::try_from(file.content.len()).unwrap_or(u64::MAX),
                sha256: content_hash(file.content).as_str().to_owned(),
            })
            .await?;
        self.put_upload_parts(&upload, file.content, |_stored| true)
            .await?;
        let blob = self.complete_attachment_upload(&upload.upload_id).await?;
        self.import_document_blob(&ImportBlobRequest {
            blob_ref: blob.blob_ref,
            name: file.name.to_owned(),
            folder_id: file.folder.cloned(),
            message: None,
        })
        .await
    }
}
