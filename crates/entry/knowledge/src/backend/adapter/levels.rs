//! The caller as the knowledge services see it, and the level an operation
//! needs.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId};
use systemprompt_knowledge::access::KnowledgeCaller;
use systemprompt_models::knowledge::KnowledgeLevel;

use super::KnowledgeStoreBackend;
use crate::backend::{KnowledgeFailure, KnowledgeRequestCaller, KnowledgeResult};

#[must_use]
pub fn knowledge_caller(caller: &KnowledgeRequestCaller) -> KnowledgeCaller {
    KnowledgeCaller {
        user: caller.user_id.clone(),
        roles: caller.roles.clone(),
        groups: Vec::new(),
    }
}

fn admit(found: Option<KnowledgeLevel>, needed: KnowledgeLevel) -> KnowledgeResult<KnowledgeLevel> {
    match found {
        Some(level) if level >= needed => Ok(level),
        Some(level) if level > KnowledgeLevel::NoAccess => Err(KnowledgeFailure::Forbidden),
        _ => Err(KnowledgeFailure::NotFound),
    }
}

impl KnowledgeStoreBackend {
    pub(super) async fn document_level(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
        needed: KnowledgeLevel,
    ) -> KnowledgeResult<KnowledgeLevel> {
        let found = self.repo.find_document_level(document, caller).await?;
        admit(found, needed)
    }

    pub(super) async fn space_level(
        &self,
        caller: &KnowledgeCaller,
        space: &KnowledgeSpaceId,
        needed: KnowledgeLevel,
    ) -> KnowledgeResult<KnowledgeLevel> {
        let found = self.repo.find_space_level(space, caller).await?;
        admit(found, needed)
    }
}
