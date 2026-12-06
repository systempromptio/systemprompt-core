//! Ranked text search over the facts a caller may see, through recall's
//! own retrieval: the full-text tier (the weighted search vector and the
//! planner, with the declared synonyms) and the subject tier (the subjects
//! the query names, by exact and trigram alias match), fused by reciprocal
//! rank under the declared tier weights. The tiers admit what recall
//! admits (confirmed facts, the caller's own proposed facts and stale
//! facts), over the caller's working-set keys at every scope level; each
//! hit then passes the per-fact visibility check.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use chrono::Utc;
use systemprompt_extension::brain::TierIds;
use systemprompt_identifiers::FactKindId;
use systemprompt_models::brain::views::{SearchHit, SearchResults};
use systemprompt_models::brain::{FactStatus, RetrievalDoc, RetrievalTier, ScopeLevel};

use super::{BrainCaller, BrainService, authority};
use crate::error::BrainResult;
use crate::recall::search_plan::SearchPolicy;
use crate::recall::tiers::{self, FullTextInput, TierFilter, matched};
use crate::recall::{fusion, held};
use crate::repository::{FactRepository, SearchTermsRepository};

const SCAN: i64 = 200;

/// A text search: the words, and the kind and statuses to keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextQuery {
    pub q: String,
    pub kind: Option<FactKindId>,
    pub statuses: Vec<FactStatus>,
    pub limit: usize,
}

fn tier_filter(caller: &BrainCaller, keys: Vec<String>, retrieval: &RetrievalDoc) -> TierFilter {
    TierFilter {
        user: caller.user_id.clone(),
        project: caller.project.clone(),
        scopes: ScopeLevel::ALL
            .iter()
            .map(|s| s.as_str().to_owned())
            .collect(),
        keys,
        include_stale: true,
        as_of: Utc::now(),
        limit: SCAN,
        links_weight: retrieval.links_weight,
        alias_min_sim: retrieval.alias_min_sim,
        max_subjects: i64::from(retrieval.max_subjects.max(1)),
        asked_kinds: Vec::new(),
        alias_longest_wins: retrieval.alias_longest_wins,
        links_depth: 1,
        links_decay: retrieval.links_decay,
        links_require_readable_anchor: false,
    }
}

fn search_policy(retrieval: &RetrievalDoc) -> SearchPolicy {
    SearchPolicy {
        max_df: retrieval.search_max_df,
        quorum: retrieval.search_quorum,
        retry_quorum: retrieval.search_retry_quorum,
        quorum_over: retrieval.search_quorum_over,
        stop_words: retrieval.search_stop_words.clone(),
        max_ndoc: u64::from(retrieval.search_max_ndoc),
        rare_alone_share: retrieval.search_rare_alone_share,
        matching: retrieval.search_match,
    }
}

impl BrainService {
    pub async fn text_search(
        &self,
        caller: &BrainCaller,
        query: &TextQuery,
    ) -> BrainResult<SearchResults> {
        let words = query.q.trim();
        if words.is_empty() || query.limit == 0 {
            return Ok(SearchResults { facts: Vec::new() });
        }
        let caller = &self.admit_project(caller).await;
        let declared = self.declared.load().await?;
        let retrieval = &declared.retrieval;
        let held = held::build(&caller.user_id, caller.project.as_deref(), &self.audiences).await;
        let filter = tier_filter(caller, held.keys.clone(), retrieval);
        let policy = search_policy(retrieval);
        let pool = self.repos.read_pool();
        let terms = SearchTermsRepository::load(pool).await?;
        let hints = tiers::normalise_hints(words);
        let subjects = matched::resolve(pool, &filter, &hints, &terms).await?;
        let input = FullTextInput {
            hints: words,
            synonyms: &declared.synonyms,
            terms: &terms,
            policy: &policy,
        };
        let (text_ids, subject_ids) = tokio::join!(
            tiers::full_text(pool, &filter, input),
            tiers::by_subject(pool, &filter, &subjects),
        );
        let fused = fusion::fuse(
            vec![
                TierIds::new(RetrievalTier::FullText, text_ids?),
                TierIds::new(RetrievalTier::Subject, subject_ids?),
            ],
            &retrieval.tiers,
            retrieval.rrf_k,
        );
        let ids: Vec<_> = fused.iter().map(|ranked| ranked.id.clone()).collect();
        let loaded = FactRepository::load(pool, &ids).await?;
        let mut visible: HashMap<_, _> = self
            .retain_visible(caller, loaded, held)
            .await?
            .into_iter()
            .map(|fact| (fact.id.clone(), fact))
            .collect();
        let facts = fused
            .into_iter()
            .filter_map(|ranked| {
                visible.remove(&ranked.id).map(|fact| SearchHit {
                    can_govern: authority::can_govern(
                        caller,
                        &fact.scope,
                        &fact.kind,
                        &declared.workflows,
                    ),
                    fact,
                    score: ranked.score,
                })
            })
            .filter(|hit| {
                query
                    .kind
                    .as_ref()
                    .is_none_or(|kind| &hit.fact.kind == kind)
            })
            .filter(|hit| query.statuses.is_empty() || query.statuses.contains(&hit.fact.status))
            .take(query.limit)
            .collect();
        Ok(SearchResults { facts })
    }
}
