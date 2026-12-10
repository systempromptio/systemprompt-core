//! Governance and declaration views: disputes, declared kinds and topics.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{BrainDisputeId, BrainFactId, FactKindId, TopicId, UserId};

use crate::brain::FieldType;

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
