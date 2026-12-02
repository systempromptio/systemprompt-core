//! The signed-in user's own governance decisions.
//!
//! `GET /api/public/hooks/decisions` lists them: every tool call the govern
//! hook decided for that user, newest first, each with its tool, verdict, the
//! policy and reason that decided it, when, and its trace id.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The rows a list answers when the query names no limit.
pub const DECISIONS_DEFAULT_LIMIT: u32 = 50;
/// The most rows one list answers, whatever the query asks for.
pub const DECISIONS_MAX_LIMIT: u32 = 200;

/// What the governance pipeline decided for one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DecisionVerdict {
    Allow,
    Warn,
    Deny,
    Pending,
}

impl DecisionVerdict {
    /// The verdict a stored `governance_decisions.decision` value names.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "allow" => Some(Self::Allow),
            "warn" => Some(Self::Warn),
            "deny" => Some(Self::Deny),
            "pending" => Some(Self::Pending),
            _ => None,
        }
    }

    /// Whether the call was let through: a warning allows, a hold denies.
    #[must_use]
    pub const fn allowed(self) -> bool {
        matches!(self, Self::Allow | Self::Warn)
    }
}

/// The query of one list: the session to narrow it to (the id the instance
/// knows the session by), how many rows, and the instant to read back from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GovernanceDecisionQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<DateTime<Utc>>,
}

impl GovernanceDecisionQuery {
    /// The limit a list honours: the asked one, bounded, or the default.
    #[must_use]
    pub fn bounded_limit(&self) -> u32 {
        self.limit
            .unwrap_or(DECISIONS_DEFAULT_LIMIT)
            .clamp(1, DECISIONS_MAX_LIMIT)
    }
}

/// One decision as the list carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GovernanceDecisionView {
    pub id: String,
    pub session_id: String,
    pub tool_name: String,
    pub verdict: DecisionVerdict,
    pub policy: String,
    pub reason: String,
    pub trace_id: Option<String>,
    pub decided_at: DateTime<Utc>,
}

/// The list: the user's decisions, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GovernanceDecisionList {
    pub decisions: Vec<GovernanceDecisionView>,
}
