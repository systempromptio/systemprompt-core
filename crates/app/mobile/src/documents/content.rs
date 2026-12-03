//! A document's content for a viewer: its bytes as stored, as PDF, Markdown
//! or DOCX, the HTML page the instance renders of it, its revisions, and an
//! earlier revision restored as a new one.
//!
//! [`Documents::edit`] sends a structured edit; it is for a Rust host, since
//! the edit vocabulary is not a binding type.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_client::PageView;
use systemprompt_identifiers::{DocumentId, DocumentRevisionId};
use systemprompt_models::documents::client::{
    ContentFormat, DocumentBytes, DriveRevision, EditOutcome, EditRequest, RenderedPage,
};

use super::Documents;
use crate::error::MobileError;
use crate::features;

/// What restoring a revision did: the revision it made, and whether that
/// revision waits as a proposal for a person instead of having landed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RestoredRevision {
    pub revision: DriveRevision,
    pub proposed: bool,
}

impl Documents {
    pub async fn edit(
        &self,
        id: DocumentId,
        request: EditRequest,
    ) -> Result<EditOutcome, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().edit_document(&id, &request).await
        })
        .await
    }
}

#[uniffi::export]
impl Documents {
    pub async fn content(
        &self,
        id: DocumentId,
        format: ContentFormat,
        revision: Option<DocumentRevisionId>,
    ) -> Result<DocumentBytes, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context
                .phone()
                .read_document_content(&id, format, revision.as_ref())
                .await
        })
        .await
    }

    pub async fn page(
        &self,
        id: DocumentId,
        view: PageView,
        revision: Option<DocumentRevisionId>,
    ) -> Result<RenderedPage, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context
                .phone()
                .read_document_page(&id, view, revision.as_ref())
                .await
        })
        .await
    }

    pub async fn revisions(&self, id: DocumentId) -> Result<Vec<DriveRevision>, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            let listed = context.phone().list_document_revisions(&id).await;
            listed.map(|listed| listed.revisions)
        })
        .await
    }

    pub async fn restore_revision(
        &self,
        id: DocumentId,
        revision: DocumentRevisionId,
        head: Option<DocumentRevisionId>,
    ) -> Result<RestoredRevision, MobileError> {
        let outcome = self
            .edit(id, EditRequest::restore(&revision, head.as_ref()))
            .await?;
        Ok(RestoredRevision {
            revision: outcome.revision().clone(),
            proposed: outcome.proposal().is_some(),
        })
    }
}
