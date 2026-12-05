//! Per-reader visibility of document-store resources for notifications.
//!
//! A document is visible to a reader who holds any level on it and whose
//! `view` the authz hook allows in probe mode, the two steps a read takes
//! (`DocumentAccessService::readable_levels_of`), with its excerpt only from
//! `comment` up; a comment follows its document, and a
//! deleted comment or trashed document is hidden. A folder is visible the same
//! way, by the level each reader holds on it (its owner, or a grant on it or
//! on a folder above it that it inherits) and a hook probe of its `view`
//! (`DocumentAccessService::readable_folder_levels_of`); a missing or
//! trashed folder, or an id that is no folder id, is hidden. The files
//! member provides it as the `CoreSeam<dyn ResourceVisibility,
//! DocumentVisibility>` the notifications slot appends.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use super::repository::DocumentRepositories;
use super::{DocumentAccessService, DocumentsError};
use async_trait::async_trait;
use systemprompt_extension::{ResourceVisibility, Visibility, VisibilityError};
use systemprompt_identifiers::{DocumentCommentId, DocumentFolderId, DocumentId, UserId};
use systemprompt_models::documents::AccessLevel;
use systemprompt_models::notifications::SubjectRef;

const DOCUMENT: &str = "document";
const FOLDER: &str = "folder";
const COMMENT: &str = "comment";

/// The [`ResourceVisibility`] for documents, folders and comments.
#[derive(Debug, Clone)]
pub struct DocumentVisibility {
    access: Arc<DocumentAccessService>,
    repos: Arc<DocumentRepositories>,
}

impl DocumentVisibility {
    #[must_use]
    pub const fn new(access: Arc<DocumentAccessService>, repos: Arc<DocumentRepositories>) -> Self {
        Self { access, repos }
    }

    async fn document(
        &self,
        document: &DocumentId,
        reader: &UserId,
    ) -> Result<Visibility, VisibilityError> {
        let found = self
            .repos
            .documents
            .find(document)
            .await
            .map_err(VisibilityError::from)?;
        let Some(document) = found else {
            return Ok(Visibility::Hidden);
        };
        let level = self
            .access
            .readable_levels_of(&document, std::slice::from_ref(reader))
            .await
            .map_err(|error| failed(DOCUMENT, error))?
            .pop()
            .flatten();
        Ok(verdict(level))
    }

    async fn documents(
        &self,
        document: &DocumentId,
        readers: &[UserId],
    ) -> Result<Vec<Visibility>, VisibilityError> {
        let found = self
            .repos
            .documents
            .find(document)
            .await
            .map_err(VisibilityError::from)?;
        let Some(document) = found else {
            return Ok(vec![Visibility::Hidden; readers.len()]);
        };
        let levels = self
            .access
            .readable_levels_of(&document, readers)
            .await
            .map_err(|error| failed(DOCUMENT, error))?;
        Ok(levels.into_iter().map(verdict).collect())
    }

    async fn folders(
        &self,
        folder: &str,
        readers: &[UserId],
    ) -> Result<Vec<Visibility>, VisibilityError> {
        let Ok(id) = DocumentFolderId::try_new(folder) else {
            return Ok(vec![Visibility::Hidden; readers.len()]);
        };
        let found = self
            .repos
            .folders
            .find(&id)
            .await
            .map_err(VisibilityError::from)?
            .filter(|folder| folder.trashed_at.is_none());
        let Some(folder) = found else {
            return Ok(vec![Visibility::Hidden; readers.len()]);
        };
        let levels = self
            .access
            .readable_folder_levels_of(&folder, readers)
            .await
            .map_err(|error| failed(FOLDER, error))?;
        Ok(levels.into_iter().map(verdict).collect())
    }

    async fn live_document_of(&self, comment: &str) -> Result<Option<DocumentId>, VisibilityError> {
        self.repos
            .comments
            .find_live_document_of(&DocumentCommentId::new(comment))
            .await
            .map_err(VisibilityError::from)
    }
}

fn verdict(level: Option<AccessLevel>) -> Visibility {
    level.map_or(Visibility::Hidden, |level| Visibility::Visible {
        excerpt_allowed: level >= AccessLevel::Comment,
    })
}

fn failed(kind: &str, error: DocumentsError) -> VisibilityError {
    VisibilityError::Other {
        kind: kind.to_owned(),
        source: Box::new(error),
    }
}

#[async_trait]
impl ResourceVisibility for DocumentVisibility {
    fn kinds(&self) -> &'static [&'static str] {
        &[DOCUMENT, FOLDER, COMMENT]
    }

    async fn visible(
        &self,
        subject: &SubjectRef,
        reader: &UserId,
    ) -> Result<Visibility, VisibilityError> {
        match subject.kind.as_str() {
            DOCUMENT => {
                self.document(&DocumentId::new(subject.id.as_str()), reader)
                    .await
            },
            COMMENT => match self.live_document_of(subject.id.as_str()).await? {
                Some(document) => self.document(&document, reader).await,
                None => Ok(Visibility::Hidden),
            },
            FOLDER => Ok(self
                .folders(subject.id.as_str(), std::slice::from_ref(reader))
                .await?
                .pop()
                .unwrap_or(Visibility::Hidden)),
            _ => Ok(Visibility::Hidden),
        }
    }

    async fn visible_many(
        &self,
        subject: &SubjectRef,
        readers: &[UserId],
    ) -> Result<Vec<Visibility>, VisibilityError> {
        match subject.kind.as_str() {
            DOCUMENT => {
                self.documents(&DocumentId::new(subject.id.as_str()), readers)
                    .await
            },
            COMMENT => match self.live_document_of(subject.id.as_str()).await? {
                Some(document) => self.documents(&document, readers).await,
                None => Ok(vec![Visibility::Hidden; readers.len()]),
            },
            FOLDER => self.folders(subject.id.as_str(), readers).await,
            _ => Ok(vec![Visibility::Hidden; readers.len()]),
        }
    }
}
