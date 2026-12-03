//! Document creation, import and metadata changes.
//!
//! A document name always ends in its format's extension (one is appended
//! when missing) so that a Drive path maps to a local file the right
//! application opens.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_identifiers::{DocumentFolderId, DocumentId, TraceId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::{DocumentAction, DocumentFormat, EditOp};

use super::content::{apply_content, apply_rich_on_new};
use super::first_revision::NewContent;
use super::lifecycle::name_taken;
use super::support::{apply_with, blocking, document_name, format_of_name, join_path};
use super::{AgentCapTarget, CreateRequest, DocumentService, DocumentView, ImportRequest};
use crate::documents::access::{AccessTarget, MoveTarget};
#[cfg(feature = "office")]
use crate::documents::codecs::inspect_package;
use crate::documents::error::DocumentsError;
use crate::documents::models::{Document, DocumentRevision, NewDocument};
use crate::documents::repository::PathMove;

impl DocumentService {
    pub async fn create_from_template(
        &self,
        who: &AuthenticatedUser,
        request: CreateRequest,
        trace: &TraceId,
    ) -> Result<(Document, DocumentRevision), DocumentsError> {
        self.check_template_limits(&request.params, &request.ops)?;
        self.authorize_create(who, request.folder.as_ref(), trace)
            .await?;
        let templates = Arc::clone(&self.templates);
        let codecs = Arc::clone(&self.codecs);
        let template_id = request.template_id.clone();
        let params = request.params;
        let ops = request.ops;
        let recorded = (!ops.is_empty()).then(|| ops.clone());
        let (content, media) = (request.content, request.media);
        let vouched = super::media_admission::vouched_by(&media);
        let instantiated = blocking(move || {
            let mut made = templates
                .instantiate(&template_id, &params, &codecs)
                .map_err(|source| DocumentsError::Template {
                    template_id,
                    source,
                })?;
            if let Some(content) = &content {
                made.bytes = apply_content(made.format, &made.bytes, content, &media)?;
            }
            if !ops.is_empty() {
                let codec =
                    codecs
                        .for_format(made.format)
                        .ok_or(DocumentsError::UnsupportedFormat {
                            format: made.format,
                        })?;
                made.bytes = if ops.iter().all(EditOp::is_rich) {
                    apply_rich_on_new(codec.as_ref(), made.format, &made.bytes, ops, &media)?
                } else {
                    apply_with(codec.as_ref(), made.format, &made.bytes, ops)?
                };
            }
            Ok(made)
        })
        .await?;
        self.create_with_bytes(
            who,
            NewContent {
                folder: request.folder,
                name: document_name(&request.name, instantiated.format)?,
                format: instantiated.format,
                template_id: Some(instantiated.template_id),
                bytes: instantiated.bytes,
                author: request.author,
                message: request.message,
                ops: recorded,
                mime_type: None,
                vouched,
                agent_content: false,
            },
        )
        .await
    }

    pub async fn import(
        &self,
        who: &AuthenticatedUser,
        request: ImportRequest,
        trace: &TraceId,
    ) -> Result<(Document, DocumentRevision), DocumentsError> {
        self.check_size(request.bytes.len())?;
        let format = request
            .format
            .or_else(|| format_of_name(&request.name))
            .unwrap_or(DocumentFormat::File);
        let name = document_name(&request.name, format)?;
        let mime_type = format
            .is_file()
            .then(|| request.mime_type.clone())
            .flatten();
        self.authorize_create(who, request.folder.as_ref(), trace)
            .await?;
        let codec = self.codec(format)?;
        #[cfg(feature = "office")]
        let caps = self.package_caps();
        let bytes = blocking(move || {
            #[cfg(feature = "office")]
            inspect_package(&request.bytes, caps)?;
            codec.project(&request.bytes)?;
            Ok(request.bytes)
        })
        .await?;
        self.create_with_bytes(
            who,
            NewContent {
                folder: request.folder,
                name,
                format,
                template_id: None,
                bytes,
                author: request.author,
                message: request.message,
                ops: None,
                mime_type,
                vouched: Vec::new(),
                agent_content: false,
            },
        )
        .await
    }

    pub(super) async fn authorize_create(
        &self,
        who: &AuthenticatedUser,
        folder: Option<&DocumentFolderId>,
        trace: &TraceId,
    ) -> Result<(), DocumentsError> {
        self.access
            .authorize(
                who,
                AccessTarget::Folder(folder.cloned()),
                DocumentAction::Create,
                trace,
            )
            .await
            .map(|_| ())
    }

    pub(super) async fn create_with_bytes(
        &self,
        who: &AuthenticatedUser,
        content: NewContent,
    ) -> Result<(Document, DocumentRevision), DocumentsError> {
        self.check_size(content.bytes.len())?;
        let blob = self.blobs.put(&content.bytes).await?;
        let document = self
            .repos
            .documents
            .insert(NewDocument {
                folder_id: content.folder.clone(),
                name: content.name.clone(),
                format: content.format,
                mime_type: content
                    .mime_type
                    .clone()
                    .unwrap_or_else(|| content.format.mime_type().to_owned()),
                template_id: content.template_id.clone(),
                owner_user_id: who.id.clone(),
                created_by: who.id.clone(),
            })
            .await
            .map_err(|error| name_taken(error, &content.name))?;
        if let Some(agent) = self.access.actor().as_agent() {
            self.repos
                .documents
                .set_created_by_agent(&document.id, &agent.name)
                .await?;
        }
        let revision = match self
            .first_revision(who, &document, blob.hash, &content)
            .await
        {
            Ok(revision) => revision,
            Err(error) => {
                if let Err(undo) = self.repos.documents.hard_delete(&document.id).await {
                    tracing::error!(
                        document_id = %document.id,
                        error = %undo,
                        "A document whose first revision failed could not be withdrawn"
                    );
                }
                return Err(error);
            },
        };
        let new_mentions = self
            .landed_mentions(&document, &revision, &content.bytes)
            .await;
        self.index_text(&document, &revision, content.bytes).await;
        self.announce_revision(&document, &revision, new_mentions)
            .await;
        let document = self.load_document(&document.id).await?;
        Ok((document, revision))
    }

    pub async fn get(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        trace: &TraceId,
    ) -> Result<DocumentView, DocumentsError> {
        let granted = self
            .access
            .authorize(
                who,
                AccessTarget::Document(document.clone()),
                DocumentAction::View,
                trace,
            )
            .await?;
        let document = granted
            .document
            .ok_or_else(|| DocumentsError::not_found("document", document))?;
        let head = self.repos.revisions.head(&document.id).await?;
        let folder_path = self.folder_path(document.folder_id.as_ref()).await?;
        Ok(DocumentView {
            document,
            head,
            my_access: granted.level,
            folder_path,
        })
    }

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
        if !self.repos.documents.rename(document, &name, paths).await? {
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
        let current = self
            .authorized_document(who, document, DocumentAction::Own, trace)
            .await?;
        self.authorize_create(who, folder, trace).await?;
        let pin = self
            .access
            .check_move(who, MoveTarget::Document(&current), folder)
            .await?;
        let before = self.holders_before(&current, &who.id).await;
        let from = self.document_path(&current).await?;
        let to = join_path(self.folder_path(folder).await?.as_deref(), &current.name);
        let paths = PathMove {
            from: &from,
            to: &to,
        };
        if !self
            .repos
            .documents
            .move_to(document, folder, paths)
            .await?
        {
            return Err(DocumentsError::not_found("document", document));
        }
        if let Some(cap) = pin {
            self.pin_agent_cap(&AgentCapTarget::Document(document.clone()), cap)
                .await?;
        }
        self.hinted_after(document, &who.id, before).await
    }
}
