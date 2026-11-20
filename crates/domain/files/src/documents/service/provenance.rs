//! Whether a document carries agent content: the flag the rendered view
//! picks its tier by, for a caller already authorised to view the document,
//! and the rule that sets it when a revision lands or settles a proposal.
//!
//! A revision is agent content when an agent stored it, or when its bytes
//! are a blob an agent uploaded for the same user: the flag follows the
//! bytes, so a page an agent uploads and a person imports is not served
//! under the wider tier. A lookup that fails refuses the write.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{ContentHash, DocumentId, DocumentProposalId, UserId};
use systemprompt_models::documents::ActorKind;

use super::DocumentService;
use super::ingest::refused;
use crate::documents::error::DocumentsError;
use crate::documents::models::{DocumentRevision, NewRevision};
use crate::documents::repository::DocumentRepository;
use crate::uploads::UploadedBy;

pub(super) async fn mark_agent_content(
    tx: &mut sqlx::PgConnection,
    document: &DocumentId,
    authored: bool,
    settles: Option<&DocumentProposalId>,
) -> Result<(), DocumentsError> {
    if authored || settles.is_some() {
        DocumentRepository::mark_agent_content_in(tx, document, authored, settles).await?;
    }
    Ok(())
}

impl DocumentService {
    pub async fn agent_content(&self, document: &DocumentId) -> Result<bool, DocumentsError> {
        Ok(self.repos.documents.agent_content(document).await?)
    }

    pub(super) fn uploader(&self) -> UploadedBy {
        UploadedBy::of(&self.access.actor())
    }

    pub(super) async fn agent_authored_new(
        &self,
        revision: &NewRevision,
    ) -> Result<bool, DocumentsError> {
        self.agent_authored(
            revision.actor_kind,
            &revision.author_user_id,
            &revision.content_sha256,
        )
        .await
    }

    pub(super) async fn agent_authored_stored(
        &self,
        revision: &DocumentRevision,
    ) -> Result<bool, DocumentsError> {
        self.agent_authored(
            revision.actor_kind,
            &revision.author_user_id,
            &revision.content_sha256,
        )
        .await
    }

    async fn agent_authored(
        &self,
        actor_kind: ActorKind,
        author: &UserId,
        content: &ContentHash,
    ) -> Result<bool, DocumentsError> {
        if actor_kind == ActorKind::Agent || self.uploader().is_agent() {
            return Ok(true);
        }
        match self.uploads.get() {
            Some(uploads) => uploads
                .agent_uploaded(author, content)
                .await
                .map_err(refused),
            None => Ok(false),
        }
    }
}
