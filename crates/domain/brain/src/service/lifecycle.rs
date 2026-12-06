//! Lifecycle actions on one fact.
//!
//! Confirm (refused while a dispute is open, which only resolving the dispute
//! ends), retract (retired, kept, never recalled), erase (deleted with a
//! tombstone so it is never extracted again), pin, unpin, field edits and
//! rescope. A field edit re-renders the statement from the kind's template
//! and is refused when it would change the fact's identity.
//!
//! A rescope moves a fact to another audience (a user's, a project's, a
//! group's or the organisation's) and changes nothing else: the caller
//! must be able to govern the fact where it is and to enter a fact of its
//! kind where it goes, so only its owner moves a personal fact and only
//! to a scope they may write, and a shared fact becomes personal only to
//! the caller. The move is one `rescoped` revision and one working-set
//! rewrite in one transaction. The source check is untouched: a fact
//! drawn from a document stays withheld from a reader who cannot read
//! that document, whatever scope it is moved to.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{Duration, Utc};
use systemprompt_identifiers::BrainFactId;
use systemprompt_models::brain::{FactRevision, FactScope, FactStatus, render_statement};

use super::{BrainCaller, BrainService, authority};
use crate::defaults::SchemaValidator;
use crate::error::{BrainError, BrainResult};
use crate::models::{FactChange, merge_fields};
use crate::pipeline::rules;
use crate::repository::FactRepository;

impl BrainService {
    pub async fn confirm(
        &self,
        caller: &BrainCaller,
        id: &BrainFactId,
    ) -> BrainResult<FactRevision> {
        let by = caller.user_id.clone();
        let default_days = self.profile.lifecycle.review_after_days;
        self.govern(caller, id, |fact, declared| {
            if fact.status == FactStatus::Disputed {
                return Err(BrainError::Conflict {
                    reason: "the fact has an open dispute; resolve the dispute instead".to_owned(),
                });
            }
            let days = declared
                .kind(&fact.kind)
                .and_then(|kind| kind.review_after_days)
                .unwrap_or(default_days);
            let review_after = Utc::now() + Duration::days(i64::from(days));
            Ok(FactChange::Confirmed {
                by,
                review_after: Some(review_after),
            })
        })
        .await
    }

    pub async fn retract(
        &self,
        caller: &BrainCaller,
        id: &BrainFactId,
        reason: &str,
    ) -> BrainResult<FactRevision> {
        let actor = caller.user_id.clone();
        let revision = self
            .govern(caller, id, |_, _| Ok(FactChange::Retracted { actor }))
            .await?;
        tracing::info!(fact_id = %id, reason, "Brain fact retracted");
        Ok(revision)
    }

    pub async fn pin(&self, caller: &BrainCaller, id: &BrainFactId) -> BrainResult<FactRevision> {
        let actor = caller.user_id.clone();
        self.govern(caller, id, |_, _| Ok(FactChange::Pinned { actor }))
            .await
    }

    pub async fn unpin(&self, caller: &BrainCaller, id: &BrainFactId) -> BrainResult<FactRevision> {
        let actor = caller.user_id.clone();
        self.govern(caller, id, |_, _| Ok(FactChange::Unpinned { actor }))
            .await
    }

    pub async fn edit_fields(
        &self,
        caller: &BrainCaller,
        id: &BrainFactId,
        // JSON: edited fields are checked against the kind's template and identity.
        edit: serde_json::Map<String, serde_json::Value>,
    ) -> BrainResult<FactRevision> {
        let actor = caller.user_id.clone();
        self.govern(caller, id, |fact, declared| {
            let kind = declared
                .kind(&fact.kind)
                .ok_or_else(|| BrainError::UnknownKind(fact.kind.clone()))?;
            let fields = merge_fields(&fact.fields, edit);
            if let Some(reason) = SchemaValidator::fields_reason(&fields, kind) {
                return Err(BrainError::InvalidFields {
                    kind: fact.kind.clone(),
                    reason,
                });
            }
            if rules::identity_of(kind, &fact.subject, &fields) != fact.identity_hash {
                return Err(BrainError::Forbidden {
                    reason: "an edit may not change the fact's identity fields".to_owned(),
                });
            }
            let statement = render_statement(&kind.statement, &fact.subject, &fields)?;
            Ok(FactChange::FieldsEdited {
                statement,
                fields,
                actor,
            })
        })
        .await
    }

    pub async fn rescope(
        &self,
        caller: &BrainCaller,
        id: &BrainFactId,
        scope: FactScope,
    ) -> BrainResult<FactRevision> {
        let actor = caller.user_id.clone();
        self.govern(caller, id, |fact, declared| {
            if scope.key().is_some_and(|key| key.trim().is_empty()) {
                return Err(BrainError::Conflict {
                    reason: "a user, project or group scope needs a key".to_owned(),
                });
            }
            if fact.scope == scope {
                return Err(BrainError::Conflict {
                    reason: "the fact is already at that scope".to_owned(),
                });
            }
            authority::may_enter(caller, &scope, &fact.kind, &declared.workflows)?;
            Ok(FactChange::Rescoped { scope, actor })
        })
        .await
    }

    pub async fn erase(&self, caller: &BrainCaller, id: &BrainFactId) -> BrainResult<()> {
        let declared = self.declared.load().await?;
        let mut tx = self.repos.write_pool().begin().await?;
        let fact = Self::fact_on(&mut tx, id).await?;
        self.may_govern_visible(caller, &fact, &declared.workflows)
            .await?;
        FactRepository::erase(&mut tx, id, Some(&caller.user_id)).await?;
        tx.commit().await?;
        tracing::info!(fact_id = %id, actor = %caller.user_id, "Brain fact erased");
        Ok(())
    }
}
