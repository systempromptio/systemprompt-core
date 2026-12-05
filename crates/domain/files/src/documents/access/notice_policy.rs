//! The read rule a document notification applies to each reader: the grant
//! step and the authz hook in probe mode, the same two steps a read takes.
//!
//! A reader who holds no level is hidden without asking the hook. Every
//! reader who holds a level is checked as themselves, acting as a person,
//! for `view` on the document or folder, with the folder chain a read sends;
//! a hook deny hides them. The hook's `probe` writes no audit row, as a
//! listing's does. A failed lookup is an error, which the notifications
//! pipeline treats as withheld; a hook that cannot decide answers deny.
//!
//! A policy hook that decides on a claim present only in a caller's token
//! cannot be reproduced at delivery, where no token exists; the built-in
//! rule-based policy reads subject attributes from the directory and matches a
//! read exactly.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::authz::{AuthzContext, AuthzDecision, EntityRef};
use systemprompt_identifiers::{TraceId, UserId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::{AccessLevel, DocumentAction};

use super::request::{HookTarget, authz_request};
use super::service::{DocumentAccessService, root_folder_entity};
use super::subjects::ReaderSubjects;
use crate::documents::agents::DocumentActor;
use crate::documents::error::DocumentsError;
use crate::documents::models::{Document, DocumentFolder};

impl DocumentAccessService {
    pub async fn readable_levels_of(
        &self,
        document: &Document,
        readers: &[UserId],
    ) -> Result<Vec<Option<AccessLevel>>, DocumentsError> {
        let subjects = self.reader_subjects(readers).await?;
        let levels = self
            .document_levels_for(document, readers, &subjects.pairs)
            .await?;
        if levels.iter().all(Option::is_none) {
            return Ok(levels);
        }
        let ancestors: Vec<_> = match &document.folder_id {
            Some(folder) => self
                .folders
                .ancestors(folder)
                .await?
                .into_iter()
                .rev()
                .collect(),
            None => Vec::new(),
        };
        let entity = EntityRef::Folder(
            document
                .folder_id
                .clone()
                .unwrap_or_else(root_folder_entity),
        );
        let context = AuthzContext::document_access(
            DocumentAction::View,
            Some(&document.id),
            document.folder_id.as_ref(),
        )
        .with_folder_ancestors(&ancestors);
        Ok(self
            .probe_readers(readers, levels, subjects, (&entity, &context))
            .await)
    }

    pub async fn readable_folder_levels_of(
        &self,
        folder: &DocumentFolder,
        readers: &[UserId],
    ) -> Result<Vec<Option<AccessLevel>>, DocumentsError> {
        let subjects = self.reader_subjects(readers).await?;
        let levels = self
            .folder_levels_for(folder, readers, &subjects.pairs)
            .await?;
        if levels.iter().all(Option::is_none) {
            return Ok(levels);
        }
        let ancestors: Vec<_> = folder.ancestor_ids.iter().rev().cloned().collect();
        let entity = EntityRef::Folder(folder.id.clone());
        let context = AuthzContext::document_access(DocumentAction::View, None, Some(&folder.id))
            .with_folder_ancestors(&ancestors);
        Ok(self
            .probe_readers(readers, levels, subjects, (&entity, &context))
            .await)
    }

    async fn probe_readers(
        &self,
        readers: &[UserId],
        levels: Vec<Option<AccessLevel>>,
        subjects: ReaderSubjects,
        (entity, context): (&EntityRef, &AuthzContext),
    ) -> Vec<Option<AccessLevel>> {
        let trace = TraceId::generate();
        let ReaderSubjects { roles, pairs } = subjects;
        let mut readable = Vec::with_capacity(readers.len());
        for (((reader, level), roles), pairs) in readers.iter().zip(levels).zip(roles).zip(pairs) {
            let Some(level) = level else {
                readable.push(None);
                continue;
            };
            let who = AuthenticatedUser::new_with_roles(
                reader.clone(),
                String::new(),
                String::new(),
                Vec::new(),
                roles.unwrap_or_default(),
            );
            let request = authz_request(HookTarget {
                who: &who,
                pairs: &pairs,
                entity: entity.clone(),
                context: context.clone(),
                trace: &trace,
                actor: DocumentActor::Human,
            });
            readable.push(match self.hook.probe(request).await {
                AuthzDecision::Allow => Some(level),
                AuthzDecision::Deny { .. } => {
                    tracing::debug!(
                        entity = ?entity,
                        user_id = %reader,
                        "Document notice withheld: the authz hook denies the reader's view"
                    );
                    None
                },
            });
        }
        readable
    }
}
