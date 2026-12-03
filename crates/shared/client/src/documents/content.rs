//! A document beyond its outline: its bytes in a format the instance serves,
//! an HTML page of it, its revisions, and a structured edit, answered as the
//! revision it landed as or the proposal it left for a person.
//!
//! Bytes and pages are read under a transfer timeout, longer than a JSON
//! call's; each names the revision it shows and the content's SHA-256 when
//! the instance sends them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use reqwest::header::ACCEPT;
use reqwest::{Method, Response, StatusCode};
use serde::de::DeserializeOwned;
use systemprompt_identifiers::{DocumentId, DocumentRevisionId};
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::client::{
    ContentFormat, DocumentBytes, DriveRevisions, EditOutcome, EditRequest, RenderedPage,
    revision_of_etag,
};

use super::DOCUMENT_ID;
use crate::phone::{PhoneClient, PhoneError, PhoneResult, send};

const TRANSFER_TIMEOUT: Duration = Duration::from_secs(180);
const CONTENT_SHA256: &str = "x-document-content-sha256";
const CONTENT_TYPE: &str = "content-type";
const CONTENT_SECURITY_POLICY: &str = "content-security-policy";
const ETAG: &str = "etag";
const FORMAT: &str = "format";
const PDF: &str = "pdf";
const REVISION: &str = "revision";
const HTML: &str = "text/html";

/// Which HTML page of a document is asked for: the rendering a reader is
/// shown, or the preview of a revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageView {
    Rendered,
    Preview,
}

fn header(response: &Response, name: &str) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

fn decoded<T: DeserializeOwned>(bytes: &[u8]) -> PhoneResult<T> {
    serde_json::from_slice(bytes).map_err(|error| PhoneError::undecodable(&error))
}

impl PhoneClient {
    pub async fn read_document_content(
        &self,
        id: &DocumentId,
        format: ContentFormat,
        revision: Option<&DocumentRevisionId>,
    ) -> PhoneResult<DocumentBytes> {
        let route = match format {
            ContentFormat::Stored | ContentFormat::Pdf => ApiPaths::DOCUMENT_CONTENT_ROUTE,
            ContentFormat::Markdown => ApiPaths::DOCUMENT_EXPORT_MARKDOWN_ROUTE,
            ContentFormat::Docx => ApiPaths::DOCUMENT_EXPORT_DOCX_ROUTE,
        };
        let url = self.url(route, &[(DOCUMENT_ID, id.as_str())])?;
        let pairs: Vec<(&str, &str)> = [
            (format == ContentFormat::Pdf).then_some((FORMAT, PDF)),
            revision.map(|revision| (REVISION, revision.as_str())),
        ]
        .into_iter()
        .flatten()
        .collect();
        let request = self
            .request(Method::GET, url)
            .query(&pairs)
            .timeout(TRANSFER_TIMEOUT);
        let response = send(request).await?;
        let content_type = header(&response, CONTENT_TYPE);
        let revision = header(&response, ETAG).and_then(|etag| revision_of_etag(&etag));
        let sha256 = header(&response, CONTENT_SHA256);
        let bytes = response.bytes().await.map_err(PhoneError::transport)?;
        Ok(DocumentBytes {
            bytes: bytes.to_vec(),
            content_type,
            revision,
            sha256,
        })
    }

    pub async fn read_document_page(
        &self,
        id: &DocumentId,
        view: PageView,
        revision: Option<&DocumentRevisionId>,
    ) -> PhoneResult<RenderedPage> {
        let route = match view {
            PageView::Rendered => ApiPaths::DOCUMENT_RENDERED_ROUTE,
            PageView::Preview => ApiPaths::DOCUMENT_PREVIEW_ROUTE,
        };
        let url = self.url(route, &[(DOCUMENT_ID, id.as_str())])?;
        let pairs: Vec<(&str, &str)> = revision
            .map(|revision| (REVISION, revision.as_str()))
            .into_iter()
            .collect();
        let request = self
            .request(Method::GET, url)
            .query(&pairs)
            .header(ACCEPT, HTML)
            .timeout(TRANSFER_TIMEOUT);
        let response = send(request).await?;
        let content_security_policy = header(&response, CONTENT_SECURITY_POLICY);
        let revision = header(&response, ETAG).and_then(|etag| revision_of_etag(&etag));
        let sha256 = header(&response, CONTENT_SHA256);
        let html = response.text().await.map_err(PhoneError::transport)?;
        Ok(RenderedPage {
            html,
            content_security_policy,
            revision,
            sha256,
        })
    }

    pub async fn list_document_revisions(&self, id: &DocumentId) -> PhoneResult<DriveRevisions> {
        let url = self.url(
            ApiPaths::DOCUMENT_REVISIONS_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn edit_document(
        &self,
        id: &DocumentId,
        request: &EditRequest,
    ) -> PhoneResult<EditOutcome> {
        let url = self.url(
            ApiPaths::DOCUMENT_EDITS_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        let response = send(self.request(Method::POST, url).json(request)).await?;
        let created = response.status() == StatusCode::CREATED;
        let bytes = response.bytes().await.map_err(PhoneError::transport)?;
        if created {
            decoded(&bytes).map(|proposed| EditOutcome::Proposed(Box::new(proposed)))
        } else {
            decoded(&bytes).map(|landed| EditOutcome::Landed(Box::new(landed)))
        }
    }
}
