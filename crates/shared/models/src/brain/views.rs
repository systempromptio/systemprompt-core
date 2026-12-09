//! The brain's read views over `/api/v1/brain`.
//!
//! The overview, fact views, recall receipts, the subject graph, ranked
//! search hits, disputes and the declared kinds and topics. A fact view and
//! a search hit say whether the caller may govern the fact, decided by the
//! rule the governance actions enforce. The instance writes them and
//! a device client reads them, field for field.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{
    AgentName, AiRequestId, BrainDisputeId, BrainFactId, BrainRecallId, FactKindId,
    GatewayConversationId, SessionId, TopicId, UserId, WorkflowId,
};

pub use super::graph_views::{BrainGraph, GraphEdge, GraphNode, GraphRef};
pub use super::usage_views::{
    BrainSources, BrainStats, SourceLanding, SourceView, SourceWeek, StatsBy, StatsCell, StatsRow,
};
use super::{BrainFact, FactStatus, FieldType, WithheldReason};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusCounts {
    pub candidate: i64,
    pub proposed: i64,
    pub confirmed: i64,
    pub disputed: i64,
    pub stale: i64,
    pub superseded: i64,
    pub retired: i64,
}

impl StatusCounts {
    #[must_use]
    pub const fn live(&self) -> i64 {
        self.candidate + self.proposed + self.confirmed + self.disputed + self.stale
    }

    #[must_use]
    pub const fn plus(self, other: Self) -> Self {
        Self {
            candidate: self.candidate + other.candidate,
            proposed: self.proposed + other.proposed,
            confirmed: self.confirmed + other.confirmed,
            disputed: self.disputed + other.disputed,
            stale: self.stale + other.stale,
            superseded: self.superseded + other.superseded,
            retired: self.retired + other.retired,
        }
    }

    pub const fn add(&mut self, status: FactStatus, count: i64) {
        match status {
            FactStatus::Candidate => self.candidate += count,
            FactStatus::Proposed => self.proposed += count,
            FactStatus::Confirmed => self.confirmed += count,
            FactStatus::Disputed => self.disputed += count,
            FactStatus::Stale => self.stale += count,
            FactStatus::Superseded => self.superseded += count,
            FactStatus::Retired => self.retired += count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KindHealth {
    pub kind: FactKindId,
    #[serde(default)]
    pub description: Option<String>,
    pub counts: StatusCounts,
    pub live: i64,
    pub review_due: i64,
    pub injected: i64,
    pub cited: i64,
    pub corrected: i64,
    #[serde(default)]
    pub cited_rate: Option<f64>,
    #[serde(default)]
    pub corrected_rate: Option<f64>,
    pub open_disputes: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverviewScope {
    Global,
    Caller,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrainOverview {
    pub scope: OverviewScope,
    pub totals: StatusCounts,
    pub kinds: Vec<KindHealth>,
    pub personal_facts: i64,
    #[serde(default)]
    pub open_proposals: Option<i64>,
    #[serde(default)]
    pub is_admin: bool,
    pub open_disputes: i64,
    pub recalls_30d: i64,
    pub injected_30d: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecallSummary {
    pub id: BrainRecallId,
    pub at: DateTime<Utc>,
    pub principal_user_id: UserId,
    #[serde(default)]
    pub session_id: Option<SessionId>,
    #[serde(default)]
    pub gateway_conversation_id: Option<GatewayConversationId>,
    pub client: String,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub workflow: Option<WorkflowId>,
    pub tokens: u32,
    #[serde(default)]
    pub skipped: Option<String>,
    pub injected_count: u32,
    pub withheld_count: u32,
    #[serde(default)]
    pub agent: Option<AgentName>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecallPage {
    pub recalls: Vec<RecallSummary>,
    #[serde(default)]
    pub next: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecallFactOutcome {
    Cited,
    Corrected,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecalledFact {
    pub fact_id: BrainFactId,
    pub revision: i32,
    #[serde(default)]
    pub kind: Option<FactKindId>,
    #[serde(default)]
    pub statement: Option<String>,
    #[serde(default)]
    pub rerank: Option<u32>,
    pub outcome: RecallFactOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WithheldCount {
    pub reason: WithheldReason,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecallDetail {
    #[serde(flatten)]
    pub recall: RecallSummary,
    pub as_of: DateTime<Utc>,
    #[serde(default)]
    pub reranker: Option<String>,
    pub injected: Vec<RecalledFact>,
    pub withheld: Vec<WithheldCount>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendered_block: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_request_id: Option<AiRequestId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    #[serde(flatten)]
    pub fact: BrainFact,
    pub score: f64,
    #[serde(default)]
    pub can_govern: bool,
}

/// Where a fact came from, in words a person reads: the source row it counts
/// under on the sources view (`source_id` and its `source_name`), the
/// named origin within it (a document's title, an external system) and the
/// person it came from (who entered it, whose session it was), each name
/// absent when the store holds none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactProvenance {
    pub source_id: String,
    pub source_name: String,
    #[serde(default)]
    pub origin_name: Option<String>,
    #[serde(default)]
    pub by: Option<UserId>,
    #[serde(default)]
    pub by_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactView {
    #[serde(flatten)]
    pub fact: BrainFact,
    #[serde(default)]
    pub can_govern: bool,
    #[serde(default)]
    pub provenance: FactProvenance,
    #[serde(default)]
    pub given_30d: u32,
    #[serde(default)]
    pub cited_30d: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactViewPage {
    pub facts: Vec<FactView>,
    #[serde(default)]
    pub next: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResults {
    pub facts: Vec<SearchHit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisputeState {
    Open,
    Resolved,
}

impl DisputeState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Resolved => "resolved",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisputeView {
    pub id: BrainDisputeId,
    pub fact_id: BrainFactId,
    pub fact_statement: String,
    pub fact_kind: FactKindId,
    pub reason: String,
    // JSON: the conflicting candidate as the pipeline stored it.
    #[serde(default)]
    pub candidate: Option<serde_json::Value>,
    #[serde(default)]
    pub similarity: Option<f64>,
    pub status: DisputeState,
    #[serde(default)]
    pub resolution: Option<String>,
    pub opened_at: DateTime<Utc>,
    #[serde(default)]
    pub resolved_by: Option<UserId>,
    #[serde(default)]
    pub resolved_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub can_govern: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisputePage {
    pub disputes: Vec<DisputeView>,
    #[serde(default)]
    pub next: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindFieldView {
    pub name: String,
    #[serde(rename = "type")]
    pub field_type: FieldType,
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KindView {
    pub kind: FactKindId,
    pub subject: String,
    #[serde(default)]
    pub description: Option<String>,
    pub fields: Vec<KindFieldView>,
    pub topics: Vec<TopicId>,
    #[serde(default)]
    pub review_after_days: Option<u32>,
    #[serde(default)]
    pub weight: Option<f64>,
    #[serde(default)]
    pub quota: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicView {
    pub id: TopicId,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub audience: Vec<String>,
}
