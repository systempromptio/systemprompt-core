//! The [`RecallQuery`] of one new turn: the request's hints, the tier
//! limits and every retrieval knob the tiers read, copied from the
//! declarations once.
//!
//! With `follow_up_weight` declared and a gateway conversation on the
//! request, the query follows up on that conversation
//! ([`super::tiers::follow_up`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::brain::RecallRequest;
use systemprompt_identifiers::FactKindId;
use systemprompt_models::brain::{FollowUp, RecallQuery};

use super::declared::DeclaredRecall;
use super::limits::TierLimits;

pub(super) fn recall_query(
    request: &RecallRequest,
    declared: &DeclaredRecall,
    limits: TierLimits,
    asked: Vec<FactKindId>,
) -> RecallQuery {
    let retrieval = &declared.retrieval;
    RecallQuery {
        subject_hints: request.subject_hints.clone(),
        limit: limits.tier,
        links_weight: retrieval.links_weight,
        synonyms: declared.synonyms.groups.clone(),
        search_max_df: retrieval.search_max_df,
        search_quorum: retrieval.search_quorum,
        search_retry_quorum: retrieval.search_retry_quorum,
        search_quorum_over: retrieval.search_quorum_over,
        alias_min_sim: retrieval.alias_min_sim,
        max_subjects: retrieval.max_subjects,
        search_stop_words: retrieval.search_stop_words.clone(),
        search_max_ndoc: retrieval.search_max_ndoc,
        search_rare_alone_share: retrieval.search_rare_alone_share,
        search_match: retrieval.search_match,
        subject_limit: limits.subject,
        asked_kinds: asked,
        alias_longest_wins: retrieval.alias_longest_wins,
        links_depth: retrieval.links_depth,
        links_decay: retrieval.links_decay,
        links_require_readable_anchor: retrieval.links_require_readable_anchor,
        follow_up: follow_up(request, retrieval.follow_up_weight),
    }
}

fn follow_up(request: &RecallRequest, weight: f64) -> Option<FollowUp> {
    let conversation = request.conversation.gateway_conversation_id.clone()?;
    (weight > 0.0).then_some(FollowUp {
        conversation,
        weight,
    })
}
