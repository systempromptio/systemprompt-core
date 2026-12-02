//! A document's thumbnail: its image bytes or the typed placeholder to draw.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_identifiers::{DocumentId, DocumentRevisionId};
use systemprompt_models::documents::client::{
    THUMBNAIL_KIND_HEADER, THUMBNAIL_SIZE_QUERY, ThumbnailPlaceholder, ThumbnailSize,
};

use super::{DriveClient, PAGE_BODY, decode, revision_of, strip_empty_query};
use crate::error::DriveError;
use crate::http::Call;

const THUMBNAIL: &str = "GET /api/v1/documents/{id}/thumbnail";

/// What `GET /api/v1/documents/{id}/thumbnail` answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriveThumbnail {
    Image {
        bytes: Vec<u8>,
        content_type: Option<String>,
        tag: Option<String>,
        size: ThumbnailSize,
    },
    Placeholder {
        placeholder: ThumbnailPlaceholder,
        tag: Option<String>,
    },
}

impl DriveClient {
    pub async fn thumbnail(
        &self,
        id: &DocumentId,
        size: ThumbnailSize,
        revision: Option<&DocumentRevisionId>,
    ) -> Result<DriveThumbnail, DriveError> {
        let mut url = self.document_url(id, &["thumbnail"])?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair(THUMBNAIL_SIZE_QUERY, size.as_str());
            if let Some(revision) = revision {
                pairs.append_pair("revision", revision.as_ref());
            }
        }
        strip_empty_query(&mut url);
        let call = Call::new(Method::GET, url, THUMBNAIL)
            .accept("*/*")
            .limits(crate::http::DEFAULT_TIMEOUT, PAGE_BODY);
        let answer = self.answer(call, &[200]).await?;
        let tag = revision_of(&answer);
        if answer.header(THUMBNAIL_KIND_HEADER).as_deref() == Some("image") {
            return Ok(DriveThumbnail::Image {
                content_type: answer.header("content-type"),
                tag,
                size,
                bytes: answer.body,
            });
        }
        Ok(DriveThumbnail::Placeholder {
            placeholder: decode(THUMBNAIL, &answer)?,
            tag,
        })
    }
}
