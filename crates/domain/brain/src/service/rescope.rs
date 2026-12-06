//! Moving a fact to another scope, as one audited `rescoped` revision.
//!
//! A move republishes a fact to a new audience, so authority to govern is
//! not enough on its own. The caller must first see the fact: a project
//! fact is read with its own project admitted, so a governor who is not a
//! member of that project is told the fact does not exist; a personal
//! fact is seen by its owner alone. The caller must then be able to
//! govern it where it is and to enter a fact of its kind where it goes,
//! and the target must be one the caller verifiably belongs to: a project
//! the caller is admitted to, a group an audience resolver enumerates for
//! the caller, or the organisation. A fact is never moved to a personal
//! scope, the caller's own included, since an administrator cannot govern
//! a personal fact and the move would take it out of every governor's
//! reach. The same scope is a conflict.
//!
//! Only a fact in a status a governor still acts on is moved: candidate,
//! proposed, confirmed or stale. A disputed fact stays where the dispute
//! was opened until the dispute is resolved, so a move cannot take it and
//! its dispute out of the disputer's sight; a superseded or retired fact
//! is history and stays where it ended. Any of the three is a conflict.
//! The `rescoped` revision records the scope the fact left and the one it
//! joined, and the log line carries both.
//!
//! The change is one revision and one working-set rewrite in one
//! transaction, and nothing else moves: identity, status, statement,
//! topics and source stay as they were, so a fact drawn from a document is
//! still withheld from a reader who cannot read the document, whatever
//! scope it is moved to. A move is not a correction: no outcome signal is
//! written for it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::BrainFactId;
use systemprompt_models::brain::{FactRevision, FactScope, FactStatus};

use super::{BrainCaller, BrainService, authority};
use crate::error::{BrainError, BrainResult};
use crate::models::FactChange;
use crate::recall::held;
use crate::recall::visible::GROUP_DIMENSION;
use crate::repository::FactRepository;

fn refused(reason: &str) -> BrainError {
    BrainError::Forbidden {
        reason: reason.to_owned(),
    }
}

impl BrainService {
    pub async fn rescope(
        &self,
        caller: &BrainCaller,
        id: &BrainFactId,
        scope: FactScope,
    ) -> BrainResult<FactRevision> {
        let declared = self.declared.load().await?;
        let mut tx = self.repos.write_pool().begin().await?;
        let fact = Self::fact_on(&mut tx, id).await?;
        let seen_as = match &fact.scope {
            FactScope::Project(key) => caller.clone().with_project(Some(key.clone())),
            FactScope::User(_) | FactScope::Group(_) | FactScope::Org => caller.clone(),
        };
        let fact = self.require_visible(&seen_as, fact).await?;
        authority::may_govern(caller, &fact.scope, &fact.kind, &declared.workflows)?;
        if fact.scope == scope {
            return Err(BrainError::Conflict {
                reason: "the fact is already at that scope".to_owned(),
            });
        }
        if !matches!(
            fact.status,
            FactStatus::Candidate
                | FactStatus::Proposed
                | FactStatus::Confirmed
                | FactStatus::Stale
        ) {
            return Err(BrainError::Conflict {
                reason: format!(
                    "a {} fact is not moved; resolve or restore it first",
                    fact.status.as_str()
                ),
            });
        }
        self.may_move_to(caller, &scope).await?;
        authority::may_enter(caller, &scope, &fact.kind, &declared.workflows)?;
        let to = scope.clone();
        let change = FactChange::Rescoped {
            scope,
            actor: caller.user_id.clone(),
        };
        let revision = FactRepository::apply(&mut tx, id, change).await?;
        tx.commit().await?;
        tracing::info!(
            fact_id = %id,
            actor = %caller.user_id,
            revision = revision.revision,
            from_level = fact.scope.level().as_str(),
            from_key = fact.scope.key().unwrap_or_default(),
            to_level = to.level().as_str(),
            to_key = to.key().unwrap_or_default(),
            "Brain fact rescoped"
        );
        Ok(revision)
    }

    async fn may_move_to(&self, caller: &BrainCaller, scope: &FactScope) -> BrainResult<()> {
        let member = match scope {
            FactScope::Org => true,
            FactScope::User(_) => {
                return Err(refused(
                    "a fact is never moved to a personal scope, where no governor could reach it",
                ));
            },
            FactScope::Project(key) => {
                let admitted = self
                    .projects
                    .admit(&caller.user_id, &caller.actor, Some(key.clone()))
                    .await;
                admitted.as_deref() == Some(key.as_str())
            },
            FactScope::Group(key) => {
                let held = held::build(&caller.user_id, None, &self.audiences).await;
                held.keys
                    .binary_search(&format!("{GROUP_DIMENSION}:{key}"))
                    .is_ok()
            },
        };
        if member {
            Ok(())
        } else {
            Err(refused(
                "the caller is not a member of the project or group the fact would move to",
            ))
        }
    }
}
