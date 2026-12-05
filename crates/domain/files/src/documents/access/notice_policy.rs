//! The read rule a document notification applies to each reader: the grant
//! step and the authz hook in probe mode, the same two steps a read takes.
//!
//! A reader who holds no level is hidden without asking the hook. Every
//! reader who holds a level is checked as themselves, acting as a person,
//! for `view` on the document, with the folder chain a read sends; a hook
//! deny hides them. The hook's `probe` writes no audit row, as a listing's
//! does. A failed lookup is an error, which the notifications pipeline
//! treats as withheld; a hook that cannot decide answers deny.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::authz::{AuthzContext, AuthzDecision, EntityRef};
use systemprompt_identifiers::{TraceId, UserId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::{AccessLevel, DocumentAction};

use super::request::{HookTarget, authz_request};
use super::service::{DocumentAccessService, root_folder_entity};
use crate::documents::agents::DocumentActor;
use crate::documents::error::DocumentsError;
use crate::documents::models::Document;

impl DocumentAccessService {
    pub async fn readable_levels_of(
        &self,
        document: &Document,
        readers: &[UserId],
    ) -> Result<Vec<Option<AccessLevel>>, DocumentsError> {
        let levels = self.levels_of(document, readers).await?;
        if levels.iter().all(Option::is_none) {
            return Ok(levels);
        }
        let roles = self.directory.roles_of_many(readers).await?;
        let mut chain = Vec::new();
        if let Some(folder) = &document.folder_id {
            chain.push(folder.clone());
            chain.extend(self.folders.ancestors(folder).await?.into_iter().rev());
        }
        let trace = TraceId::generate();
        let mut readable = Vec::with_capacity(readers.len());
        for ((reader, level), roles) in readers.iter().zip(levels).zip(roles) {
            let Some(level) = level else {
                readable.push(None);
                continue;
            };
            let roles = roles.unwrap_or_default();
            let pairs = self.pairs_with_roles(reader, &roles).await?;
            let who = AuthenticatedUser::new_with_roles(
                reader.clone(),
                String::new(),
                String::new(),
                Vec::new(),
                roles,
            );
            let context = AuthzContext::document_access(
                DocumentAction::View,
                Some(&document.id),
                document.folder_id.as_ref(),
            )
            .with_folder_ancestors(chain.get(1..).unwrap_or_default());
            let request = authz_request(HookTarget {
                who: &who,
                pairs: &pairs,
                entity: EntityRef::Folder(
                    document
                        .folder_id
                        .clone()
                        .unwrap_or_else(root_folder_entity),
                ),
                context,
                trace: &trace,
                actor: DocumentActor::Human,
            });
            readable.push(match self.hook.probe(request).await {
                AuthzDecision::Allow => Some(level),
                AuthzDecision::Deny { .. } => {
                    tracing::debug!(
                        document_id = %document.id,
                        user_id = %reader,
                        "Document notice withheld: the authz hook denies the reader's view"
                    );
                    None
                },
            });
        }
        Ok(readable)
    }
}
