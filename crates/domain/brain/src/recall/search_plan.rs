//! The full-text tier's query plan: which of a message's words a fact
//! must carry, and which only rank it.
//!
//! Every word of three or more characters is expanded to its synonym
//! group. A group's document share is that of its most common member. A
//! group no fact carries is dropped (a novel word must not empty the
//! tier); a group above `search_max_df` is too common to narrow the
//! candidates and only ranks; of the informative groups, rarest first, a
//! `search_quorum` share (at least one) is required. The filter is the
//! conjunction of the required groups, each a disjunction of its members;
//! the rank is the disjunction of every group. Without statistics every
//! group ranks and the filter is the disjunction of all of them.
//!
//! A declared stop word (`SearchPolicy::stop_words`, lower-case tokens
//! as the tokeniser yields them: `what's` is seen as `what`) is dropped
//! before expansion, so it is never a group, never required and never
//! ranks. Once any stop word is declared, a message whose remaining
//! groups are all too common to narrow the candidates plans nothing,
//! where the undeclared policy keeps the disjunction of those groups as
//! the filter; without statistics the undeclared behaviour holds either
//! way, since no group can be told common.
//!
//! `SearchPolicy::max_ndoc` (0 = off) bounds the rows the filter can
//! match: a conjunction matches at most the rarest required group's
//! document count, a disjunction at most the sum of its groups' counts
//! (a group's count is its most common lexeme's, the count its share is
//! taken from). A filter whose bound is above `max_ndoc` plans nothing:
//! the message carries no word selective enough to be worth ranking that
//! many rows. Without statistics every count is zero and the bound never
//! applies.
//!
//! `SearchPolicy::rare_alone_share` (0 = off): when the rarest
//! informative group's share is at or under it, that group alone is
//! required, whatever the quorum would have asked beside it. A proper
//! noun one fact carries then finds that fact even when the message's
//! other informative word is one the fact does not use ("Akeneo for
//! product data" against "Akeneo PIM as the product master"); a client
//! name carried by dozens of facts stays above the share and keeps its
//! quorum, so a negative prompt gains nothing.
//!
//! `SearchPolicy::matching` is what the filter asks of a fact. At
//! `SearchMatch::Rarest` the plan is the one above. At `SearchMatch::Any`
//! a fact must carry at least the quorum's count of the informative
//! groups, whichever they are, and never fewer than two: the plan's
//! filter is the disjunction of the informative groups (the index's
//! part) and its [`MatchCount`] names each group and the count the tier
//! holds a hit to, ranking by groups carried before cover density. One
//! rare word of an unrelated message then matches nothing, and a
//! paraphrase that misses a fact's rarest word still finds it through
//! two others. A message with a single informative group plans that
//! group alone when `rare_alone_share` admits it and nothing otherwise,
//! and the `max_ndoc` bound is taken over the rarest groups a hit cannot
//! avoid (all but the count less one). The rare-alone rule does not
//! lower the count of a message with two or more informative groups.
//!
//! The share is counted over the informative
//! groups (`QuorumUnit::Groups`) or over the query words those groups
//! absorbed (`QuorumUnit::Words`, where a group that merged two words of
//! the message counts twice); and [`SearchPolicy::retry`] is the policy
//! of the second pass the full-text tier runs at `retry_quorum` when the
//! first returns nothing, `None` when no second pass is declared or it
//! would require no fewer groups.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::brain::{QuorumUnit, SearchMatch, SynonymsDoc};

pub use super::search_policy::SearchPolicy;
use super::synonyms::expand;
use crate::repository::SearchTerms;

const MAX_QUERY_WORDS: usize = 32;
const MIN_WORD_CHARS: usize = 3;
const MIN_ANY_MATCH: usize = 2;

/// `to_tsquery('simple', …)` text for the filter and the rank, and the
/// match count a hit is held to when the policy matches any groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPlan {
    pub filter: String,
    pub rank: String,
    pub count: Option<MatchCount>,
}

/// The informative groups, each as `to_tsquery` text, and how many of
/// them a fact must carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchCount {
    pub groups: Vec<String>,
    pub at_least: i64,
}

#[derive(Debug, Clone, PartialEq)]
struct Group {
    tsquery: String,
    share: f64,
    ndoc: u64,
    members: Vec<String>,
    words: usize,
}

#[must_use]
pub fn plan(
    hints: &str,
    synonyms: &SynonymsDoc,
    terms: &SearchTerms,
    policy: &SearchPolicy,
) -> Option<SearchPlan> {
    let groups = groups_of(hints, synonyms, terms, policy);
    if groups.is_empty() {
        return None;
    }
    let rank = disjunction(&groups);
    let mut informative: Vec<&Group> = groups
        .iter()
        .filter(|g| g.share > 0.0 && g.share <= policy.max_df)
        .collect();
    if informative.is_empty() {
        if !policy.stop_words.is_empty() && terms.total > 0 {
            return None;
        }
        let bound: u64 = groups.iter().map(|g| g.ndoc).sum();
        return policy.within_bound(bound).then(|| SearchPlan {
            filter: rank.clone(),
            rank,
            count: None,
        });
    }
    informative.sort_by(|a, b| a.share.total_cmp(&b.share));
    if policy.matching == SearchMatch::Any {
        return plan_any(&informative, rank, policy);
    }
    if informative
        .first()
        .is_some_and(|rarest| !policy.within_bound(rarest.ndoc))
    {
        return None;
    }
    let units = match policy.quorum_over {
        QuorumUnit::Groups => informative.len(),
        QuorumUnit::Words => informative.iter().map(|g| g.words).sum(),
    };
    let required = if informative
        .first()
        .is_some_and(|g| policy.rare_alone(g.share))
    {
        1
    } else {
        quorum_count(units, policy.quorum).min(informative.len())
    };
    let filter = informative
        .iter()
        .take(required)
        .map(|g| g.tsquery.clone())
        .collect::<Vec<_>>()
        .join(" & ");
    Some(SearchPlan {
        filter,
        rank,
        count: None,
    })
}

fn plan_any(informative: &[&Group], rank: String, policy: &SearchPolicy) -> Option<SearchPlan> {
    if let [only] = informative {
        return (policy.rare_alone(only.share) && policy.within_bound(only.ndoc)).then(|| {
            SearchPlan {
                filter: only.tsquery.clone(),
                rank,
                count: None,
            }
        });
    }
    let units = match policy.quorum_over {
        QuorumUnit::Groups => informative.len(),
        QuorumUnit::Words => informative.iter().map(|g| g.words).sum(),
    };
    let at_least = quorum_count(units, policy.quorum)
        .max(MIN_ANY_MATCH)
        .min(informative.len());
    let unavoidable = informative.len() + 1 - at_least;
    let bound: u64 = informative.iter().take(unavoidable).map(|g| g.ndoc).sum();
    if !policy.within_bound(bound) {
        return None;
    }
    let groups: Vec<String> = informative.iter().map(|g| g.tsquery.clone()).collect();
    Some(SearchPlan {
        filter: groups.join(" | "),
        rank,
        count: Some(MatchCount {
            groups,
            at_least: i64::try_from(at_least).unwrap_or(i64::MAX),
        }),
    })
}

fn quorum_count(units: usize, quorum: f64) -> usize {
    // Why: lint-ok: a count of groups or words, at most thirty-two; the ceil is
    // exact.
    let wanted = (units as f64 * quorum.clamp(0.0, 1.0)).ceil() as usize;
    wanted.clamp(1, units.max(1))
}

fn groups_of(
    hints: &str,
    synonyms: &SynonymsDoc,
    terms: &SearchTerms,
    policy: &SearchPolicy,
) -> Vec<Group> {
    let mut seen: Vec<String> = Vec::new();
    let mut asked: Vec<String> = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    for word in hints.split(|c: char| !c.is_alphanumeric()) {
        let word = word.to_lowercase();
        if word.chars().count() < MIN_WORD_CHARS
            || asked.contains(&word)
            || policy.is_stop_word(&word)
        {
            continue;
        }
        asked.push(word.clone());
        if seen.contains(&word) {
            if let Some(group) = groups.iter_mut().find(|g| g.members.contains(&word)) {
                group.words += 1;
            }
            continue;
        }
        let members: Vec<String> = expand(synonyms, &word)
            .into_iter()
            .map(str::to_lowercase)
            .collect();
        if members.iter().any(|m| seen.contains(m)) {
            continue;
        }
        seen.extend(members.iter().cloned());
        if let Some(group) = group_of(&members, terms) {
            groups.push(group);
        }
        if seen.len() >= MAX_QUERY_WORDS {
            break;
        }
    }
    groups
}

fn group_of(members: &[String], terms: &SearchTerms) -> Option<Group> {
    let mut share: f64 = 0.0;
    let mut ndoc: u64 = 0;
    let mut alternatives = Vec::new();
    for member in members {
        let lexemes: Vec<&str> = member
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        if lexemes.is_empty() {
            continue;
        }
        share = lexemes.iter().map(|w| terms.share(w)).fold(share, f64::max);
        ndoc = lexemes
            .iter()
            .map(|w| terms.ndoc_of(w))
            .fold(ndoc, u64::max);
        alternatives.push(lexemes.join(" <-> "));
    }
    (!alternatives.is_empty()).then(|| Group {
        tsquery: if alternatives.len() == 1 {
            alternatives.remove(0)
        } else {
            format!("({})", alternatives.join(" | "))
        },
        share,
        ndoc,
        members: members.to_vec(),
        words: 1,
    })
}

fn disjunction(groups: &[Group]) -> String {
    groups
        .iter()
        .map(|g| g.tsquery.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}
