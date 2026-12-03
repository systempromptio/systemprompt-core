//! The bodies a document's life cycle is asked with: renaming or moving it or
//! a folder, copying it and handing it to another owner.
//!
//! A key left out keeps what the instance holds; a move names its
//! [`MoveTarget`], and the top level is sent as `null`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Serialize, Serializer};

use systemprompt_identifiers::{DocumentFolderId, UserId};

/// Where a move puts a document or a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveTarget<'a> {
    TopLevel,
    Folder(&'a DocumentFolderId),
}

impl<'a> MoveTarget<'a> {
    #[must_use]
    pub fn of(folder: Option<&'a DocumentFolderId>) -> Self {
        folder.map_or(Self::TopLevel, Self::Folder)
    }
}

impl Serialize for MoveTarget<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::TopLevel => serializer.serialize_none(),
            Self::Folder(folder) => folder.serialize(serializer),
        }
    }
}

/// Body of `PATCH /api/v1/documents/{id}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct UpdateDocumentRequest<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<MoveTarget<'a>>,
}

/// Body of `PATCH /api/v1/document-folders/{id}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct UpdateFolderRequest<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<MoveTarget<'a>>,
}

/// Body of `POST /api/v1/documents/{id}/copy`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct CopyDocumentRequest<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<&'a DocumentFolderId>,
}

/// Body of `POST /api/v1/documents/{id}/transfer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TransferRequest<'a> {
    pub transfer_to: &'a UserId,
}
