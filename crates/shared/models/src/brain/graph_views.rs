//! The subject graph view of `/api/v1/brain/graph`.
//!
//! Subjects as nodes with their fact counts, kinds, topics and how often
//! recall gave and a response cited their facts in the last 30 days, and the
//! facts that link one subject to another as edges. Re-exported from
//! [`super::views`], where the other read views are.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{BrainFactId, FactKindId, TopicId};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GraphRef {
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphNode {
    pub subject_kind: String,
    pub subject_id: String,
    #[serde(default)]
    pub display_name: Option<String>,
    pub fact_count: u32,
    pub kinds: Vec<FactKindId>,
    pub topics: Vec<TopicId>,
    #[serde(default)]
    pub given_30d: u32,
    #[serde(default)]
    pub cited_30d: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from: GraphRef,
    pub to: GraphRef,
    pub via_kind: FactKindId,
    #[serde(default)]
    pub via_field: Option<String>,
    pub fact_id: BrainFactId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub truncated: bool,
}
