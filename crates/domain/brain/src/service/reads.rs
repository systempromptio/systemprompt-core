//! Reads for the REST and MCP surfaces: one fact, a filtered listing, a
//! fact's revision timeline (a `rescoped` revision names a scope it moved
//! between only to a reader who belongs to it), and the why-view (the
//! in-context importance terms and whether recall would withhold it, read in
//! the caller's admitted project whatever project the context names). Each
//! applies recall's per-fact visibility; a hidden fact reads as not found. A
//! listing reads only facts reachable through the caller's working-set keys, in
//! keyset pages, and keeps reading until the page is full of visible facts or
//! the listing ends, or until it has read `MAX_PASSES` batches, when it
//! answers the visible facts found so far, perhaps fewer than the page size,
//! with the cursor of the last row read. A fact view adds whether the caller
//! may govern the fact, decided by the rule the governance actions enforce over
//! the facts already read, its provenance with the names the subject store
//! holds, and how often recall gave it and a response cited it in the last 30
//! days (store-wide for an admin, the caller's own recalls otherwise): two
//! queries per page, none per fact.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{Duration, Utc};
use serde::Serialize;
use systemprompt_identifiers::BrainFactId;
use systemprompt_manifest::profile::StalePolicy;
use systemprompt_models::brain::views::{FactView, FactViewPage};
use systemprompt_models::brain::{
    BrainFact, FactRevision, FactScope, RecallCtx, SubjectKey, WithheldReason, WorkflowProfileDecl,
};

use super::graph::USE_DAYS;
use super::provenance::{provenance, provenance_keys};
use super::{BrainCaller, BrainService, authority};
use crate::error::{BrainError, BrainResult};
use crate::models::{FactCursor, FactFilter, FactPage};
use crate::recall::held;
use crate::recall::lifecycle::lifecycle_withheld;
use crate::recall::score::{self, ImportanceTerms, ScoreInput};
use crate::recall::visible::GROUP_DIMENSION;

/// Why a fact would rank where it does for a recall context.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FactWhy {
    pub fact: BrainFact,
    pub terms: ImportanceTerms,
    pub withheld: Option<WithheldReason>,
}

pub(crate) const MAX_PASSES: usize = 10;

fn view(
    caller: &BrainCaller,
    fact: BrainFact,
    workflows: &[WorkflowProfileDecl],
    names: &BTreeMap<SubjectKey, String>,
    used: &HashMap<String, (i64, i64)>,
) -> FactView {
    let (given, cited) = used.get(fact.id.as_str()).copied().unwrap_or((0, 0));
    FactView {
        can_govern: authority::can_govern(caller, &fact.scope, &fact.kind, workflows),
        provenance: provenance(&fact.source, names),
        given_30d: u32::try_from(given).unwrap_or(u32::MAX),
        cited_30d: u32::try_from(cited).unwrap_or(u32::MAX),
        fact,
    }
}

fn admitted_ctx(ctx: &RecallCtx, caller: &BrainCaller) -> RecallCtx {
    let mut admitted = ctx.clone();
    if admitted.project != caller.project {
        admitted.workflow = None;
    }
    admitted.project.clone_from(&caller.project);
    admitted
}

impl BrainService {
    pub async fn get(&self, caller: &BrainCaller, id: &BrainFactId) -> BrainResult<BrainFact> {
        let caller = self.admit_project(caller).await;
        self.get_admitted(&caller, id).await
    }

    async fn get_admitted(&self, caller: &BrainCaller, id: &BrainFactId) -> BrainResult<BrainFact> {
        let fact = self
            .repos
            .facts
            .find(id)
            .await?
            .ok_or_else(|| BrainError::NotFound(id.clone()))?;
        self.require_visible(caller, fact).await
    }

    pub async fn get_view(&self, caller: &BrainCaller, id: &BrainFactId) -> BrainResult<FactView> {
        let fact = self.get(caller, id).await?;
        let mut views = self.views(caller, vec![fact]).await?;
        views.pop().ok_or_else(|| BrainError::NotFound(id.clone()))
    }

    async fn views(
        &self,
        caller: &BrainCaller,
        facts: Vec<BrainFact>,
    ) -> BrainResult<Vec<FactView>> {
        let declared = self.declared.load().await?;
        let keys: Vec<SubjectKey> = facts
            .iter()
            .flat_map(|fact| provenance_keys(&fact.source))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let names = self.repos.subjects.list_display_names(&keys).await?;
        let ids: Vec<String> = facts
            .iter()
            .map(|fact| fact.id.as_str().to_owned())
            .collect();
        let since = Utc::now() - Duration::days(USE_DAYS);
        let used: HashMap<String, (i64, i64)> = self
            .repos
            .recalls
            .list_fact_use_since(&ids, (!caller.is_admin()).then_some(&caller.user_id), since)
            .await?
            .into_iter()
            .map(|(id, given, cited)| (id, (given, cited)))
            .collect();
        Ok(facts
            .into_iter()
            .map(|fact| view(caller, fact, &declared.workflows, &names, &used))
            .collect())
    }

    pub async fn search_views(
        &self,
        caller: &BrainCaller,
        filter: &FactFilter,
    ) -> BrainResult<FactViewPage> {
        let FactPage { facts, next } = self.search(caller, filter).await?;
        let facts = self.views(caller, facts).await?;
        Ok(FactViewPage { facts, next })
    }

    pub async fn search(&self, caller: &BrainCaller, filter: &FactFilter) -> BrainResult<FactPage> {
        let caller = &self.admit_project(caller).await;
        let want = usize::try_from(filter.limit).unwrap_or(0);
        let mut facts = Vec::with_capacity(want);
        if want == 0 {
            return Ok(FactPage { facts, next: None });
        }
        let mut after = filter
            .after
            .as_deref()
            .map(|token| FactCursor::decode(token, &caller.user_id))
            .transpose()?;
        let held = held::build(&caller.user_id, caller.project.as_deref(), &self.audiences).await;
        let mut passes = 0;
        loop {
            passes += 1;
            let mut batch = self
                .repos
                .facts
                .list_reachable(filter, &held.keys, after.as_ref())
                .await?;
            batch.sort_by(|a, b| (b.updated_at, b.id.as_str()).cmp(&(a.updated_at, a.id.as_str())));
            let exhausted = batch.len() < want;
            let Some(last) = batch.last().map(FactCursor::at) else {
                return Ok(FactPage { facts, next: None });
            };
            let visible = self.retain_visible(caller, batch, held.clone()).await?;
            for fact in visible {
                facts.push(fact);
                if facts.len() == want {
                    let at = facts.last().map(FactCursor::at);
                    let next = if exhausted && at.as_ref() == Some(&last) {
                        None
                    } else {
                        at.map(|cursor| cursor.encode(&caller.user_id))
                    };
                    return Ok(FactPage { facts, next });
                }
            }
            if exhausted {
                return Ok(FactPage { facts, next: None });
            }
            if passes == MAX_PASSES {
                let next = Some(last.encode(&caller.user_id));
                return Ok(FactPage { facts, next });
            }
            after = Some(last);
        }
    }

    pub async fn timeline(
        &self,
        caller: &BrainCaller,
        id: &BrainFactId,
    ) -> BrainResult<Vec<FactRevision>> {
        self.get(caller, id).await?;
        let mut revisions = self.repos.revisions.list(id).await?;
        for revision in &mut revisions {
            if let Some(moved) = revision.moved.as_mut() {
                if !self.names_scope_to(caller, moved.from.as_ref()).await {
                    moved.from = None;
                }
                if !self.names_scope_to(caller, moved.to.as_ref()).await {
                    moved.to = None;
                }
            }
        }
        Ok(revisions)
    }

    async fn names_scope_to(&self, caller: &BrainCaller, scope: Option<&FactScope>) -> bool {
        match scope {
            None => false,
            Some(FactScope::Org) => true,
            Some(FactScope::User(owner)) => owner == &caller.user_id,
            Some(FactScope::Project(key)) => {
                let admitted = self
                    .projects
                    .admit(&caller.user_id, &caller.actor, Some(key.clone()))
                    .await;
                admitted.as_deref() == Some(key.as_str())
            },
            Some(FactScope::Group(key)) => {
                let held = held::build(&caller.user_id, None, &self.audiences).await;
                held.keys
                    .binary_search(&format!("{GROUP_DIMENSION}:{key}"))
                    .is_ok()
            },
        }
    }

    pub async fn why(
        &self,
        caller: &BrainCaller,
        id: &BrainFactId,
        ctx: &RecallCtx,
    ) -> BrainResult<FactWhy> {
        let caller = self.admit_project(caller).await;
        let fact = self.get_admitted(&caller, id).await?;
        let declared = self.declared.load().await?;
        let ctx = admitted_ctx(ctx, &caller);
        let input = ScoreInput {
            config: &declared.importance,
            ctx: &ctx,
            subject_matched: false,
        };
        let terms = score::in_context(&fact, &input);
        let inject_stale = self.profile.recall.stale == StalePolicy::Marker;
        let withheld = lifecycle_withheld(&fact, ctx.as_of, inject_stale);
        Ok(FactWhy {
            fact,
            terms,
            withheld,
        })
    }
}
