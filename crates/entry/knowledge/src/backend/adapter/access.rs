//! Spaces, the access panel, grants, inheritance and the people to grant.
//!
//! The people come from the users directory: active accounts that are
//! neither bots nor anonymous, matched by word prefix.
//!
//! Editing a space or changing who may reach a space or a document needs
//! `manage` there; reading the panel needs `read`. A `none` grant on a
//! document cuts what it inherits; on a space there is nothing to cut, so it
//! removes the subject's space grant instead.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId};
use systemprompt_knowledge::access::KnowledgeCaller;
use systemprompt_models::knowledge::exchange::{KnowledgePerson, KnowledgeTarget};
use systemprompt_models::knowledge::{
    KnowledgeAccessPanel, KnowledgeGrant, KnowledgeGrantChange, KnowledgeInheritChange,
    KnowledgeLevel, KnowledgeSpace, KnowledgeSpaceEdit,
};

use systemprompt_users::User;

use super::KnowledgeStoreBackend;
use crate::backend::{KnowledgeFailure, KnowledgeResult};

const PEOPLE_PAGE: i64 = 20;

fn person(user: User) -> KnowledgePerson {
    let name = [user.display_name, user.full_name]
        .into_iter()
        .flatten()
        .find(|name| !name.is_empty())
        .unwrap_or(user.name);
    KnowledgePerson {
        id: user.id,
        name,
        email: Some(user.email),
    }
}

impl KnowledgeStoreBackend {
    pub(super) async fn change_space(
        &self,
        caller: &KnowledgeCaller,
        space: &KnowledgeSpaceId,
        edit: &KnowledgeSpaceEdit,
    ) -> KnowledgeResult<KnowledgeSpace> {
        self.space_level(caller, space, KnowledgeLevel::Manage)
            .await?;
        self.repo
            .update_space(space, edit)
            .await?
            .ok_or(KnowledgeFailure::NotFound)
    }

    pub(super) async fn panel(
        &self,
        caller: &KnowledgeCaller,
        target: &KnowledgeTarget,
    ) -> KnowledgeResult<KnowledgeAccessPanel> {
        let (space, document) = self.target(caller, target, KnowledgeLevel::Read).await?;
        Ok(self
            .repo
            .get_access_panel(&space, document.as_ref(), caller)
            .await?)
    }

    pub(super) async fn change_grants(
        &self,
        caller: &KnowledgeCaller,
        target: &KnowledgeTarget,
        grants: &[KnowledgeGrantChange],
    ) -> KnowledgeResult<KnowledgeAccessPanel> {
        let (space, document) = self.target(caller, target, KnowledgeLevel::Manage).await?;
        for change in grants {
            if document.is_none() && change.level == KnowledgeLevel::NoAccess {
                self.repo
                    .delete_grant(&space, None, &change.subject)
                    .await?;
                continue;
            }
            let grant = KnowledgeGrant {
                space: space.clone(),
                document: document.clone(),
                subject: change.subject.clone(),
                level: change.level,
            };
            self.repo.set_grant(&grant, &caller.user).await?;
        }
        Ok(self
            .repo
            .get_access_panel(&space, document.as_ref(), caller)
            .await?)
    }

    pub(super) async fn change_inherit(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
        change: KnowledgeInheritChange,
    ) -> KnowledgeResult<KnowledgeAccessPanel> {
        self.document_level(caller, document, KnowledgeLevel::Manage)
            .await?;
        let updated = self
            .repo
            .set_inherit(document, change, &caller.user)
            .await?;
        Ok(self
            .repo
            .get_access_panel(&updated.space, Some(document), caller)
            .await?)
    }

    pub(super) async fn find_people(
        &self,
        query: &str,
        limit: Option<u32>,
    ) -> KnowledgeResult<Vec<KnowledgePerson>> {
        let limit = limit.map_or(PEOPLE_PAGE, i64::from);
        let found = self
            .users
            .search_active_by_prefix(query, limit)
            .await
            .map_err(|error| KnowledgeFailure::Unavailable(Box::new(error)))?;
        Ok(found.into_iter().map(person).collect())
    }

    async fn target(
        &self,
        caller: &KnowledgeCaller,
        target: &KnowledgeTarget,
        needed: KnowledgeLevel,
    ) -> KnowledgeResult<(KnowledgeSpaceId, Option<KnowledgeDocumentId>)> {
        match target {
            KnowledgeTarget::Space(space) => {
                self.space_level(caller, space, needed).await?;
                Ok((space.clone(), None))
            },
            KnowledgeTarget::Document(document) => {
                self.document_level(caller, document, needed).await?;
                let node = self
                    .repo
                    .find_document(document)
                    .await?
                    .ok_or(KnowledgeFailure::NotFound)?;
                Ok((node.space, Some(document.clone())))
            },
        }
    }
}
