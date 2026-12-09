//! The subject graph a caller may see. Only live facts (candidate,
//! proposed, confirmed, disputed, stale) the caller passes the per-fact
//! visibility check for count: a subject is a node because such a fact
//! names it, and an edge is such a fact's link from its own subject to a
//! subject one of its entity fields names. With no subject the graph is
//! the most-linked subjects over the caller's visible facts and the edges
//! among them; with one it is that subject's neighbourhood to the depth.
//! Each node carries how often recall gave its facts in the last 30 days and
//! how often a response cited them: over every principal's recalls for an
//! admin, over the caller's own recalls for anyone else.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{Duration, Utc};

use systemprompt_identifiers::{FactKindId, TopicId};
use systemprompt_models::brain::views::{BrainGraph, GraphEdge, GraphNode, GraphRef};
use systemprompt_models::brain::{BrainFact, FactStatus, SUBJECT_FIELD, SubjectKey};

use super::{BrainCaller, BrainService};
use crate::error::BrainResult;
use crate::models::FactFilter;
use crate::recall::held;
use crate::repository::{FactLinkRepository, FactRepository};

const LIVE: [FactStatus; 5] = [
    FactStatus::Candidate,
    FactStatus::Proposed,
    FactStatus::Confirmed,
    FactStatus::Disputed,
    FactStatus::Stale,
];
const SCAN: usize = 2000;
const PAGE: i64 = 500;
pub(crate) const USE_DAYS: i64 = 30;

/// Which part of the graph to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphQuery {
    pub subject: Option<SubjectKey>,
    pub kind: Option<FactKindId>,
    pub topic: Option<TopicId>,
    pub depth: u8,
    pub limit: usize,
}

#[derive(Default)]
struct NodeAcc {
    facts: BTreeSet<String>,
    kinds: BTreeSet<FactKindId>,
    topics: BTreeSet<TopicId>,
    hop: usize,
}

fn graph_ref(subject: &SubjectKey) -> GraphRef {
    GraphRef {
        kind: subject.kind.clone(),
        id: subject.id.clone(),
    }
}

impl BrainService {
    pub async fn graph(&self, caller: &BrainCaller, query: &GraphQuery) -> BrainResult<BrainGraph> {
        let caller = &self.admit_project(caller).await;
        let (facts, scanned_out) = match &query.subject {
            None => self.graph_scan(caller, query).await?,
            Some(subject) => self.graph_around(caller, query, subject).await?,
        };
        let ids: Vec<_> = facts.iter().map(|fact| fact.id.clone()).collect();
        let links = FactLinkRepository::list_for_facts(self.repos.read_pool(), &ids).await?;
        let by_id: BTreeMap<_, &BrainFact> = facts.iter().map(|f| (f.id.clone(), f)).collect();
        let mut nodes: BTreeMap<SubjectKey, NodeAcc> = BTreeMap::new();
        let mut edges = Vec::new();
        for (fact_id, link) in &links {
            let Some(fact) = by_id.get(fact_id) else {
                continue;
            };
            let node = nodes.entry(link.subject.clone()).or_default();
            node.facts.insert(fact.id.as_str().to_owned());
            node.kinds.insert(fact.kind.clone());
            node.topics.extend(fact.topics.iter().cloned());
            if link.via_field != SUBJECT_FIELD && link.subject != fact.subject {
                edges.push(GraphEdge {
                    from: graph_ref(&fact.subject),
                    to: graph_ref(&link.subject),
                    via_kind: fact.kind.clone(),
                    via_field: Some(link.via_field.clone()),
                    fact_id: fact.id.clone(),
                });
            }
        }
        if let Some(center) = &query.subject {
            Self::hops(&mut nodes, center, &edges);
        }
        let mut ranked: Vec<(SubjectKey, NodeAcc)> = nodes.into_iter().collect();
        ranked.sort_by(|(ak, a), (bk, b)| {
            (a.hop, std::cmp::Reverse(a.facts.len()), ak).cmp(&(
                b.hop,
                std::cmp::Reverse(b.facts.len()),
                bk,
            ))
        });
        let truncated = scanned_out || ranked.len() > query.limit;
        ranked.truncate(query.limit);
        let kept: BTreeSet<GraphRef> = ranked.iter().map(|(key, _)| graph_ref(key)).collect();
        edges.retain(|edge| kept.contains(&edge.from) && kept.contains(&edge.to));
        let keys: Vec<SubjectKey> = ranked.iter().map(|(key, _)| key.clone()).collect();
        let names = self.repos.subjects.list_display_names(&keys).await?;
        let used = self.fact_use(caller, &ranked).await?;
        let nodes = ranked
            .into_iter()
            .map(|(key, acc)| graph_node(names.get(&key).cloned(), key, acc, &used))
            .collect();
        Ok(BrainGraph {
            nodes,
            edges,
            truncated,
        })
    }

    async fn fact_use(
        &self,
        caller: &BrainCaller,
        ranked: &[(SubjectKey, NodeAcc)],
    ) -> BrainResult<HashMap<String, (i64, i64)>> {
        let kept_facts: Vec<String> = ranked
            .iter()
            .flat_map(|(_, acc)| acc.facts.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let since = Utc::now() - Duration::days(USE_DAYS);
        Ok(self
            .repos
            .recalls
            .list_fact_use_since(
                &kept_facts,
                (!caller.is_admin()).then_some(&caller.user_id),
                since,
            )
            .await?
            .into_iter()
            .map(|(id, given, cited)| (id, (given, cited)))
            .collect())
    }

    fn hops(nodes: &mut BTreeMap<SubjectKey, NodeAcc>, center: &SubjectKey, edges: &[GraphEdge]) {
        for node in nodes.values_mut() {
            node.hop = usize::MAX;
        }
        let mut frontier = vec![graph_ref(center)];
        let mut hop = 0;
        while !frontier.is_empty() {
            let mut next = Vec::new();
            for at in frontier {
                let key = SubjectKey::new(at.kind.clone(), at.id.clone());
                let Some(node) = nodes.get_mut(&key).filter(|node| node.hop > hop) else {
                    continue;
                };
                node.hop = hop;
                for edge in edges {
                    if edge.from == at {
                        next.push(edge.to.clone());
                    } else if edge.to == at {
                        next.push(edge.from.clone());
                    }
                }
            }
            frontier = next;
            hop += 1;
        }
    }

    fn keep(query: &GraphQuery, fact: &BrainFact) -> bool {
        query.kind.as_ref().is_none_or(|kind| &fact.kind == kind)
            && query
                .topic
                .as_ref()
                .is_none_or(|topic| fact.topics.contains(topic))
    }

    async fn graph_scan(
        &self,
        caller: &BrainCaller,
        query: &GraphQuery,
    ) -> BrainResult<(Vec<BrainFact>, bool)> {
        let mut filter = FactFilter::new()
            .with_statuses(LIVE.to_vec())
            .with_limit(PAGE);
        if let Some(kind) = &query.kind {
            filter = filter.with_kind(kind.clone());
        }
        let mut facts = Vec::new();
        loop {
            let page = self.search(caller, &filter).await?;
            facts.extend(page.facts.into_iter().filter(|f| Self::keep(query, f)));
            match page.next {
                Some(next) if facts.len() < SCAN => filter = filter.with_after(next),
                Some(_) => return Ok((facts, true)),
                None => return Ok((facts, false)),
            }
        }
    }

    async fn graph_around(
        &self,
        caller: &BrainCaller,
        query: &GraphQuery,
        center: &SubjectKey,
    ) -> BrainResult<(Vec<BrainFact>, bool)> {
        let held = held::build(&caller.user_id, caller.project.as_deref(), &self.audiences).await;
        let scan = i64::try_from(SCAN).unwrap_or(i64::MAX);
        let mut seen_subjects: BTreeSet<SubjectKey> = BTreeSet::from([center.clone()]);
        let mut frontier = vec![center.clone()];
        let mut facts: BTreeMap<String, BrainFact> = BTreeMap::new();
        let mut truncated = false;
        for _ in 0..query.depth.max(1) {
            let pool = self.repos.read_pool();
            let ids = FactLinkRepository::list_live_facts_linking(pool, &frontier, scan).await?;
            truncated |= ids.len() >= SCAN;
            let fresh: Vec<_> = ids
                .into_iter()
                .filter(|id| !facts.contains_key(id.as_str()))
                .collect();
            let loaded = FactRepository::load(pool, &fresh).await?;
            let visible = self.retain_visible(caller, loaded, held.clone()).await?;
            let visible: Vec<BrainFact> = visible
                .into_iter()
                .filter(|fact| Self::keep(query, fact))
                .collect();
            let fresh_ids: Vec<_> = visible.iter().map(|fact| fact.id.clone()).collect();
            let links = FactLinkRepository::list_for_facts(pool, &fresh_ids).await?;
            frontier = links
                .into_iter()
                .map(|(_, link)| link.subject)
                .filter(|subject| seen_subjects.insert(subject.clone()))
                .collect();
            for fact in visible {
                facts.insert(fact.id.as_str().to_owned(), fact);
            }
            if frontier.is_empty() {
                break;
            }
        }
        Ok((facts.into_values().collect(), truncated))
    }
}

fn graph_node(
    display_name: Option<String>,
    key: SubjectKey,
    acc: NodeAcc,
    used: &HashMap<String, (i64, i64)>,
) -> GraphNode {
    let (given, cited) = acc
        .facts
        .iter()
        .filter_map(|id| used.get(id))
        .fold((0i64, 0i64), |(g, c), (given, cited)| {
            (g + given, c + cited)
        });
    GraphNode {
        display_name,
        subject_kind: key.kind,
        subject_id: key.id,
        fact_count: u32::try_from(acc.facts.len()).unwrap_or(u32::MAX),
        kinds: acc.kinds.into_iter().collect(),
        topics: acc.topics.into_iter().collect(),
        given_30d: u32::try_from(given).unwrap_or(u32::MAX),
        cited_30d: u32::try_from(cited).unwrap_or(u32::MAX),
    }
}
