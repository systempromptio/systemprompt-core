//! [`DecisionAnalyticsRepository`]: the composable read side over
//! `governance_decisions` that dashboards, audit views and reports build on.
//!
//! Every read takes one [`DecisionFilter`] and answers one shape: an
//! aggregate grouped by up to two [`DecisionDimension`]s, a time series, a
//! page of rows, one row by id, or reference prefix suggestions. A caller
//! that scopes by its own tables resolves the member set first and passes it
//! as `user_ids`; a join to another member's table (an AI request's session)
//! is two reads, never one statement.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod aggregates;
mod rows;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use systemprompt_identifiers::{
    AgentId, ContextId, GovernanceDecisionId, PluginId, SessionId, ToolUseId, TraceId, UserId,
};
use systemprompt_models::errors::RepositoryError;

use crate::authz::types::DecisionTag;

#[derive(Debug, Clone)]
pub struct DecisionAnalyticsRepository {
    pool: Arc<PgPool>,
}

/// The `governance_decisions` rows one read covers; every `None` is
/// unconstrained.
#[derive(Debug, Clone, Default)]
pub struct DecisionFilter {
    pub since: Option<DateTime<Utc>>,
    pub until: Option<DateTime<Utc>>,
    pub user_ids: Option<Vec<UserId>>,
    pub session_ids: Option<Vec<SessionId>>,
    pub context_id: Option<ContextId>,
    pub trace_id: Option<TraceId>,
    pub decisions: Option<Vec<DecisionTag>>,
    pub policy: Option<String>,
    pub tool_name: Option<String>,
    pub agent_id: Option<AgentId>,
    pub search: Option<String>,
}

/// A column an aggregate or series groups decisions by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecisionDimension {
    Policy,
    Decision,
    Tool,
    User,
    Agent,
    AgentScope,
    Plugin,
    Session,
    Trace,
    Context,
    HourOfDay,
}

impl DecisionDimension {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Policy => "policy",
            Self::Decision => "decision",
            Self::Tool => "tool",
            Self::User => "user",
            Self::Agent => "agent",
            Self::AgentScope => "agent_scope",
            Self::Plugin => "plugin",
            Self::Session => "session",
            Self::Trace => "trace",
            Self::Context => "context",
            Self::HourOfDay => "hour_of_day",
        }
    }
}

/// One group of an aggregate; `secret_denied` and `scope_denied` are the
/// denials of the `secret_scan` and `agent_scope` policies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DecisionAggregate {
    pub key: String,
    pub sub_key: String,
    pub total: i64,
    pub allowed: i64,
    pub warned: i64,
    pub denied: i64,
    pub pending: i64,
    pub secret_denied: i64,
    pub scope_denied: i64,
    pub distinct_users: i64,
    pub distinct_tools: i64,
    pub distinct_sessions: i64,
    pub first_at: Option<DateTime<Utc>>,
    pub last_at: Option<DateTime<Utc>>,
}

/// One point of a series; a bucket in a bounded window with no decisions is
/// present with zero counts and an empty key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionSeriesPoint {
    pub bucket_start: DateTime<Utc>,
    pub key: String,
    pub total: i64,
    pub allowed: i64,
    pub warned: i64,
    pub denied: i64,
    pub distinct_users: i64,
}

/// One recorded decision.
#[derive(Debug, Clone, PartialEq)]
pub struct DecisionRow {
    pub id: GovernanceDecisionId,
    pub created_at: DateTime<Utc>,
    pub user_id: UserId,
    pub session_id: SessionId,
    pub context_id: ContextId,
    pub trace_id: Option<TraceId>,
    pub tool_name: String,
    pub agent_id: Option<AgentId>,
    pub agent_scope: Option<String>,
    pub plugin_id: Option<PluginId>,
    pub decision: DecisionTag,
    pub policy: String,
    pub reason: String,
    // JSON: the governance audit blob as the engine wrote it (`DecisionAudit`).
    pub evaluated_rules: serde_json::Value,
    pub tool_use_id: Option<ToolUseId>,
    pub actor_kind: String,
    pub actor_id: String,
}

/// A trace or session id that starts with the typed prefix, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionReferenceSuggestion {
    pub is_trace: bool,
    pub reference: String,
    pub last_at: Option<DateTime<Utc>>,
}

fn decision_tags(filter: &DecisionFilter) -> Option<Vec<&'static str>> {
    filter
        .decisions
        .as_ref()
        .map(|tags| tags.iter().map(|tag| tag.as_str()).collect())
}

impl DecisionAnalyticsRepository {
    pub const fn from_pool(pool: Arc<PgPool>) -> Self {
        Self { pool }
    }

    pub async fn totals(
        &self,
        filter: &DecisionFilter,
    ) -> Result<DecisionAggregate, RepositoryError> {
        Ok(self
            .aggregate(filter, None, None, 1)
            .await?
            .into_iter()
            .next()
            .unwrap_or_default())
    }
}
