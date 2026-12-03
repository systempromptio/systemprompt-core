//! The values the Drive client's calls take and answer beside the protocol
//! types: a listing query, rendered pages and document bytes, the read view, an
//! edit's outcome and a local file to import.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use bytes::Bytes;
use systemprompt_identifiers::{ContextId, DocumentFolderId};
use systemprompt_models::documents::client::DriveScope;
pub use systemprompt_models::documents::client::{
    ContentFormat, DocumentBytes, EditOutcome, RenderedPage,
};

/// What `GET /api/v1/documents` lists, one page at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListQuery {
    pub scope: DriveScope,
    pub folder: Option<DocumentFolderId>,
    pub query: Option<String>,
    pub sort: Option<String>,
    pub limit: Option<u32>,
    pub cursor: Option<String>,
}

impl Default for ListQuery {
    fn default() -> Self {
        Self {
            scope: DriveScope::Mine,
            folder: None,
            query: None,
            sort: None,
            limit: None,
            cursor: None,
        }
    }
}

/// Which view of a document's nodes `GET /{id}/read` answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadView {
    Outline,
    Text,
}

impl ReadView {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Outline => "outline",
            Self::Text => "text",
        }
    }
}

/// A local file to make a document of.
#[derive(Debug, Clone)]
pub struct ImportFile {
    pub name: String,
    pub bytes: Bytes,
    pub mime: Option<String>,
    pub folder_id: Option<DocumentFolderId>,
    pub message: Option<String>,
    pub context_id: Option<ContextId>,
}
