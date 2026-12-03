//! The mentions a landed revision adds over its parent, carried on its
//! `document.revision.created` event.
//!
//! A format the rich-text model does not read reports none. A revision whose
//! bytes or parent cannot be read reports none too, and says so in the log:
//! a missed mention is logged, never invented.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::documents::{DocumentFormat, DocumentMention};

use super::DocumentService;
use super::support::blocking;
use crate::documents::error::DocumentsError;
use crate::documents::model::formats::{ModelError, import_rich_text};
use crate::documents::model::new_mentions;
use crate::documents::models::{Document, DocumentRevision};

/// Why the mentions of a landed revision could not be told.
#[derive(Debug, thiserror::Error)]
enum MentionsUnread {
    #[error(transparent)]
    Read(#[from] DocumentsError),
    #[error(transparent)]
    Model(#[from] ModelError),
}

fn added(
    format: DocumentFormat,
    base: Option<&[u8]>,
    landed: &[u8],
) -> Result<Vec<DocumentMention>, ModelError> {
    let landed = match import_rich_text(format, landed) {
        Ok(model) => model,
        Err(ModelError::Unsupported) => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let base = base
        .map(|bytes| import_rich_text(format, bytes))
        .transpose()?
        .unwrap_or_default();
    Ok(new_mentions(&base, &landed))
}

impl DocumentService {
    pub(super) async fn landed_mentions(
        &self,
        document: &Document,
        revision: &DocumentRevision,
        landed: &[u8],
    ) -> Vec<DocumentMention> {
        match self.mentions_over_parent(document, revision, landed).await {
            Ok(found) => found,
            Err(error) => {
                tracing::warn!(
                    document_id = %document.id,
                    revision_id = %revision.id,
                    error = %error,
                    "New mentions of the landed revision not reported"
                );
                Vec::new()
            },
        }
    }

    async fn mentions_over_parent(
        &self,
        document: &Document,
        revision: &DocumentRevision,
        landed: &[u8],
    ) -> Result<Vec<DocumentMention>, MentionsUnread> {
        let base = match &revision.parent_revision_id {
            Some(parent) => {
                let parent = self
                    .repos
                    .revisions
                    .find(parent)
                    .await
                    .map_err(DocumentsError::from)?
                    .ok_or_else(|| DocumentsError::not_found("revision", parent))?;
                Some(self.revision_bytes(&parent).await?)
            },
            None => None,
        };
        let format = document.format;
        let landed = landed.to_vec();
        Ok(blocking(move || Ok(added(format, base.as_deref(), &landed))).await??)
    }
}
