//! [`AiRequestAnalyticsRepository`]: the composable read side over
//! `ai_requests` that dashboards and reports build on.
//!
//! Every read takes one [`AiRequestFilter`] (window, users, traffic,
//! session, context, trace, status, actor, model, provider) and answers one
//! shape: an aggregate grouped by up to two [`AiRequestDimension`]s, a time
//! series in [`systemprompt_models::analytics::TimeBucket`] steps, a page of
//! rows, a latency histogram, or a reference lookup. A caller that scopes by
//! its own tables (groups, projects) resolves the member set first and passes
//! it as `user_ids`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod aggregates;
mod lookups;
mod series;
mod tool_calls;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{
    ActorKindTag, AiRequestId, ClientSessionId, ContextId, SessionId, TraceId, UserId,
};
use systemprompt_traits::RequestStatus;

pub use lookups::{AiRequestReference, AiRequestReferenceKind, ReferenceSuggestion};
pub use tool_calls::ToolCallCount;

const ERROR_TAGS: [&str; 2] = [
    RequestStatus::Failed.as_str(),
    RequestStatus::Rejected.as_str(),
];

#[must_use]
#[derive(Debug, Clone)]
pub struct AiRequestAnalyticsRepository {
    pool: Arc<PgPool>,
}

impl AiRequestAnalyticsRepository {
    pub fn new(db: &DbPool) -> Self {
        Self { pool: db.pool() }
    }
}

/// The rows of `ai_requests` one analytics read covers; every `None` is
/// unconstrained.
#[derive(Debug, Clone, Default)]
pub struct AiRequestFilter {
    pub since: Option<DateTime<Utc>>,
    pub until: Option<DateTime<Utc>>,
    pub user_ids: Option<Vec<UserId>>,
    pub production_only: bool,
    pub session_id: Option<SessionId>,
    pub context_id: Option<ContextId>,
    pub trace_id: Option<TraceId>,
    pub statuses: Option<Vec<RequestStatus>>,
    pub actor_kind: Option<ActorKindTag>,
    pub actor_id: Option<String>,
    pub exclude_actor_kind: Option<ActorKindTag>,
    pub model: Option<String>,
    pub provider: Option<String>,
}

/// A column an aggregate or series groups `ai_requests` by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AiRequestDimension {
    Model,
    Provider,
    RequestedModel,
    Status,
    User,
    ClientKind,
    BillingSource,
    Session,
    Context,
    Trace,
    HourOfDay,
    RequestKind,
    ClientSession,
}

impl AiRequestDimension {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Provider => "provider",
            Self::RequestedModel => "requested_model",
            Self::Status => "status",
            Self::User => "user",
            Self::ClientKind => "client_kind",
            Self::BillingSource => "billing_source",
            Self::Session => "session",
            Self::Context => "context",
            Self::Trace => "trace",
            Self::HourOfDay => "hour_of_day",
            Self::RequestKind => "request_kind",
            Self::ClientSession => "client_session",
        }
    }
}

/// One group of an aggregate: `key` and `sub_key` are the first and second
/// dimension's values (empty when that dimension is not asked for).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AiRequestAggregate {
    pub key: String,
    pub sub_key: String,
    pub requests: i64,
    pub errors: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_creation_tokens: i64,
    pub reasoning_tokens: i64,
    pub total_tokens: i64,
    pub cost_microdollars: i64,
    pub distinct_users: i64,
    pub distinct_sessions: i64,
    pub distinct_contexts: i64,
    pub distinct_traces: i64,
    pub distinct_models: i64,
    pub p50_latency_ms: Option<f64>,
    pub p95_latency_ms: Option<f64>,
    pub p99_latency_ms: Option<f64>,
    pub total_latency_ms: i64,
    pub avg_latency_ms: Option<f64>,
    pub first_at: Option<DateTime<Utc>>,
    pub last_at: Option<DateTime<Utc>>,
}

/// One point of a series; with no dimension `key` is empty.
///
/// A bucket in a bounded window with no requests is present with zero
/// counts. A split series cuts its window into equal buckets and has no
/// dimension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiRequestSeriesPoint {
    pub bucket_start: DateTime<Utc>,
    pub key: String,
    pub requests: i64,
    pub errors: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub total_tokens: i64,
    pub cost_microdollars: i64,
    pub active_users: i64,
}

/// One `ai_requests` row as a list or detail view reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiRequestRow {
    pub id: AiRequestId,
    pub request_id: String,
    pub user_id: UserId,
    pub session_id: Option<SessionId>,
    pub client_session_id: Option<ClientSessionId>,
    pub context_id: ContextId,
    pub trace_id: Option<TraceId>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub requested_model: Option<String>,
    pub status: RequestStatus,
    pub client_kind: String,
    pub actor_kind: String,
    pub actor_id: String,
    pub input_tokens: Option<i32>,
    pub output_tokens: Option<i32>,
    pub cache_read_tokens: Option<i32>,
    pub cache_creation_tokens: Option<i32>,
    pub reasoning_tokens: Option<i32>,
    pub tokens_used: Option<i32>,
    pub max_tokens: Option<i32>,
    pub cost_microdollars: i64,
    pub latency_ms: Option<i32>,
    pub upstream_latency_ms: Option<i32>,
    pub is_streaming: bool,
    pub request_kind: String,
    pub route_match: Option<String>,
    pub finish_reason: Option<String>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// The count of timed requests whose latency falls in histogram bucket
/// `bucket` (Postgres `width_bucket` numbering over the caller's edges).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatencyBucket {
    pub bucket: i32,
    pub count: i64,
}

struct FilterBinds<'a> {
    since: Option<DateTime<Utc>>,
    until: Option<DateTime<Utc>>,
    user_ids: Option<&'a [UserId]>,
    production_only: bool,
    session_id: Option<&'a SessionId>,
    context_id: Option<&'a ContextId>,
    trace_id: Option<&'a TraceId>,
    statuses: Option<Vec<&'static str>>,
    actor_kind: Option<&'static str>,
    actor_id: Option<&'a str>,
    exclude_actor_kind: Option<&'static str>,
    model: Option<&'a str>,
    provider: Option<&'a str>,
}

impl<'a> FilterBinds<'a> {
    fn of(filter: &'a AiRequestFilter) -> Self {
        Self {
            since: filter.since,
            until: filter.until,
            user_ids: filter.user_ids.as_deref(),
            production_only: filter.production_only,
            session_id: filter.session_id.as_ref(),
            context_id: filter.context_id.as_ref(),
            trace_id: filter.trace_id.as_ref(),
            statuses: filter
                .statuses
                .as_ref()
                .map(|statuses| statuses.iter().map(|s| s.as_str()).collect()),
            actor_kind: filter.actor_kind.map(ActorKindTag::as_str),
            actor_id: filter.actor_id.as_deref(),
            exclude_actor_kind: filter.exclude_actor_kind.map(ActorKindTag::as_str),
            model: filter.model.as_deref(),
            provider: filter.provider.as_deref(),
        }
    }
}
