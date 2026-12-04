//! Renaming a document and moving it between folders: a name already held in
//! the destination namespace (the folder's documents, or at the root the
//! owner's root documents) reads back as `NameTaken`.
//!
//! Moving needs ownership of the document (which covers renaming it), the right
//! to create in the destination and the agent rules' consent, each checked once
//! before anything is written. A move that carries a new name writes the name,
//! the folder and the path change in one statement, so a refusal, a taken name
//! or a vanished destination leaves the document as it was and sends no hint.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{DocumentFolderId, DocumentId, TraceId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::DocumentAction;

use super::name_conflicts::name_taken;
use super::support::{document_name, join_path};
use super::{AgentCapTarget, DocumentService};
use crate::documents::access::MoveTarget;
use crate::documents::agents::AgentCap;
use crate::documents::error::DocumentsError;
use crate::documents::models::Document;
use crate::documents::repository::PathMove;

impl DocumentService {
    pub async fn rename(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        name: &str,
        trace: &TraceId,
    ) -> Result<Document, DocumentsError> {
        let current = self
            .authorized_document(who, document, DocumentAction::Edit, trace)
            .await?;
        let name = document_name(name, current.format)?;
        let folder = self.folder_path(current.folder_id.as_ref()).await?;
        let from = join_path(folder.as_deref(), &current.name);
        let to = join_path(folder.as_deref(), &name);
        let paths = PathMove {
            from: &from,
            to: &to,
        };
        if !self
            .repos
            .documents
            .rename(document, &name, paths)
            .await
            .map_err(|error| name_taken(error, &name))?
        {
            return Err(DocumentsError::not_found("document", document));
        }
        self.hinted(document, &who.id).await
    }

    pub async fn move_to(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        folder: Option<&DocumentFolderId>,
        trace: &TraceId,
    ) -> Result<Document, DocumentsError> {
        self.relocate(who, document, (None, folder), trace).await
    }

    pub(super) async fn relocate(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        (name, folder): (Option<&str>, Option<&DocumentFolderId>),
        trace: &TraceId,
    ) -> Result<Document, DocumentsError> {
        let (current, pin) = self.move_authority(who, document, folder, trace).await?;
        let name = name
            .map(|name| document_name(name, current.format))
            .transpose()?;
        let landed = name.as_deref().unwrap_or(&current.name);
        let before = self.holders_before(&current, &who.id).await;
        let from = self.document_path(&current).await?;
        let to = join_path(self.folder_path(folder).await?.as_deref(), landed);
        let paths = PathMove {
            from: &from,
            to: &to,
        };
        if !self
            .repos
            .documents
            .move_to(document, folder, name.as_deref(), paths)
            .await
            .map_err(|error| name_taken(error, landed))?
        {
            return Err(DocumentsError::not_found("document", document));
        }
        if let Some(cap) = pin {
            self.pin_agent_cap(&AgentCapTarget::Document(document.clone()), cap)
                .await?;
        }
        self.hinted_after(document, &who.id, before).await
    }

    async fn move_authority(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        folder: Option<&DocumentFolderId>,
        trace: &TraceId,
    ) -> Result<(Document, Option<AgentCap>), DocumentsError> {
        let current = self
            .authorized_document(who, document, DocumentAction::Own, trace)
            .await?;
        self.authorize_create(who, folder, trace).await?;
        let pin = self
            .access
            .check_move(who, MoveTarget::Document(&current), folder)
            .await?;
        Ok((current, pin))
    }
}
