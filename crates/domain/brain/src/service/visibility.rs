//! The read side's visibility: the same per-fact check recall applies,
//! for the caller's actor and project. A fact the caller may not see is
//! reported as not found, so its existence does not leak; a governance
//! action refused on such a fact is reported the same way. A service built
//! without a source access check reads no sourced fact. Every read that
//! takes a caller's project admits it first ([`BrainService::admit_project`]):
//! a project the caller is not a member of reads as no project.
//!
//! A notice about a fact reaches a reader only when that reader, acting as
//! themselves (a person), would see the fact through the same check. For a
//! project-scoped fact the readers' membership of that project is asked
//! once for the whole batch, and a reader reads in the project only when a
//! member; every other reader, and every reader of a fact in another scope,
//! reads with no project. An unknown fact is seen by nobody, a failed
//! membership check makes nobody a member, and an administrator's roles add
//! nothing the read surface does not already show.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Duration;

use systemprompt_extension::brain::{
    RecallPrincipal, SourceAccess, SourceAccessError, SourceVerdict,
};
use systemprompt_identifiers::{BrainFactId, UserId};
use systemprompt_models::auth::RequestActor;
use systemprompt_models::brain::{BrainFact, FactScope, WorkflowProfileDecl};
use systemprompt_models::notifications::SubjectRef;
use systemprompt_models::origin::ClientKind;

use super::{BrainCaller, BrainService, authority};
use crate::error::{BrainError, BrainResult};
use crate::recall::held::HeldKeys;
use crate::recall::visible::{Verdict, Visibility};

#[derive(Debug, Clone, Copy)]
pub(crate) struct NoSourceAccess;

#[async_trait::async_trait]
impl SourceAccess for NoSourceAccess {
    async fn readable(
        &self,
        _subject: &SubjectRef,
        _reader: &UserId,
        _actor: &RequestActor,
    ) -> Result<SourceVerdict, SourceAccessError> {
        Ok(SourceVerdict::Hidden)
    }
}

fn principal(caller: &BrainCaller) -> RecallPrincipal {
    RecallPrincipal {
        user_id: caller.user_id.clone(),
        client: ClientKind::Unknown,
        actor: caller.actor.clone(),
        project: caller.project.clone(),
        client_id: None,
    }
}

impl BrainService {
    pub async fn admit_project(&self, caller: &BrainCaller) -> BrainCaller {
        let project = self
            .projects
            .admit(&caller.user_id, &caller.actor, caller.project.clone())
            .await;
        caller.clone().with_project(project)
    }

    pub(super) async fn visibility(&self) -> BrainResult<Visibility> {
        let declared = self.declared.load().await?;
        let timeout = Duration::from_millis(self.profile.consumer.source_timeout_ms);
        Ok(Visibility::new(Arc::clone(&self.source_access), timeout)
            .with_audiences(self.audiences.clone())
            .with_topics(declared.topics.clone()))
    }

    pub(super) async fn retain_visible(
        &self,
        caller: &BrainCaller,
        facts: Vec<BrainFact>,
        held: HeldKeys,
    ) -> BrainResult<Vec<BrainFact>> {
        let visibility = self.visibility().await?.with_held(held);
        Ok(visibility.retain_visible(facts, &principal(caller)).await)
    }

    pub(super) async fn require_visible(
        &self,
        caller: &BrainCaller,
        fact: BrainFact,
    ) -> BrainResult<BrainFact> {
        let caller = &self.admit_project(caller).await;
        let visibility = self.visibility().await?;
        match visibility.check(&fact, &principal(caller)).await {
            Verdict::Visible => Ok(fact),
            Verdict::Withheld(_) => Err(BrainError::NotFound(fact.id)),
        }
    }

    pub async fn visible_to_readers(
        &self,
        id: &BrainFactId,
        readers: &[UserId],
    ) -> BrainResult<Vec<bool>> {
        let Some(fact) = self.repos.facts.find(id).await? else {
            return Ok(vec![false; readers.len()]);
        };
        let visibility = self.visibility().await?;
        let project = match &fact.scope {
            FactScope::Project(key) => Some(key.as_str()),
            FactScope::User(_) | FactScope::Group(_) | FactScope::Org => None,
        };
        let members = match project {
            Some(key) => {
                self.projects
                    .members(key, readers, &RequestActor::Human)
                    .await
            },
            None => vec![false; readers.len()],
        };
        let mut verdicts = Vec::with_capacity(readers.len());
        for (reader, member) in readers.iter().zip(members) {
            let caller = BrainCaller::new(reader.clone(), Vec::new())
                .with_actor(RequestActor::Human)
                .with_project(project.filter(|_| member).map(str::to_owned));
            let verdict = visibility.check(&fact, &principal(&caller)).await;
            verdicts.push(matches!(verdict, Verdict::Visible));
        }
        Ok(verdicts)
    }

    pub(super) async fn may_govern_visible(
        &self,
        caller: &BrainCaller,
        fact: &BrainFact,
        workflows: &[WorkflowProfileDecl],
    ) -> BrainResult<()> {
        let Err(refusal) = authority::may_govern(caller, &fact.scope, &fact.kind, workflows) else {
            return Ok(());
        };
        let caller = &self.admit_project(caller).await;
        let visibility = self.visibility().await?;
        match visibility.check(fact, &principal(caller)).await {
            Verdict::Visible => Err(refusal),
            Verdict::Withheld(_) => Err(BrainError::NotFound(fact.id.clone())),
        }
    }
}
