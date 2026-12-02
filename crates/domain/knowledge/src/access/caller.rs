//! The caller of a knowledge operation and the level it holds.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::UserId;

use super::ADMIN_ROLE;
use crate::error::KnowledgeError;
use crate::model::{KnowledgeAccessEntry, KnowledgeGrant, KnowledgeLevel, KnowledgeSubject};

/// Who is asking: a user with the roles and groups they hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeCaller {
    pub user: UserId,
    pub roles: Vec<String>,
    pub groups: Vec<String>,
}

impl KnowledgeCaller {
    #[must_use]
    pub fn is_admin(&self) -> bool {
        self.roles.iter().any(|role| role == ADMIN_ROLE)
    }

    #[must_use]
    pub fn holds(&self, subject: &KnowledgeSubject) -> bool {
        match subject.kind {
            crate::model::KnowledgeSubjectKind::User => subject.id == self.user.as_str(),
            crate::model::KnowledgeSubjectKind::Role => self.roles.contains(&subject.id),
            crate::model::KnowledgeSubjectKind::Group => self.groups.contains(&subject.id),
        }
    }

    #[must_use]
    pub fn level_in(&self, entries: &[KnowledgeAccessEntry]) -> Option<KnowledgeLevel> {
        entries
            .iter()
            .filter(|entry| self.holds(&entry.subject))
            .map(|entry| entry.level)
            .max()
    }

    pub fn require(
        found: Option<KnowledgeLevel>,
        needed: KnowledgeLevel,
    ) -> Result<KnowledgeLevel, KnowledgeError> {
        found
            .filter(|level| *level >= needed)
            .ok_or(KnowledgeError::Forbidden { needed })
    }
}

#[must_use]
pub fn space_level(
    caller: &KnowledgeCaller,
    owner: Option<&UserId>,
    grants: &[KnowledgeGrant],
) -> Option<KnowledgeLevel> {
    if caller.is_admin() || owner.is_some_and(|owner| owner == &caller.user) {
        return Some(KnowledgeLevel::Manage);
    }
    grants
        .iter()
        .filter(|grant| grant.document.is_none() && caller.holds(&grant.subject))
        .map(|grant| grant.level)
        .filter(|level| *level > KnowledgeLevel::NoAccess)
        .max()
}
