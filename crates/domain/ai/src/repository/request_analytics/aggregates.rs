//! Aggregates, series, pages and the latency histogram of
//! [`AiRequestAnalyticsRepository`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use systemprompt_identifiers::{
    AiRequestId, ClientSessionId, ContextId, SessionId, TraceId, UserId,
};
use systemprompt_models::analytics::TimeBucket;
use systemprompt_traits::{RepositoryError, RequestStatus};

use super::{
    AiRequestAggregate, AiRequestAnalyticsRepository, AiRequestDimension, AiRequestFilter,
    AiRequestRow, AiRequestSeriesPoint, FilterBinds, LatencyBucket,
};

impl AiRequestAnalyticsRepository {
    pub async fn totals(
        &self,
        filter: &AiRequestFilter,
    ) -> Result<AiRequestAggregate, RepositoryError> {
        Ok(self
            .aggregate(filter, None, None, 1)
            .await?
            .into_iter()
            .next()
            .unwrap_or_default())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one query! literal over the thirteen shared filter binds"
    )]
    pub async fn aggregate(
        &self,
        filter: &AiRequestFilter,
        by: Option<AiRequestDimension>,
        then_by: Option<AiRequestDimension>,
        limit: i64,
    ) -> Result<Vec<AiRequestAggregate>, RepositoryError> {
        let b = FilterBinds::of(filter);
        sqlx::query_as!(
            AiRequestAggregate,
            r#"
            SELECT
                CASE $14::text WHEN 'model' THEN COALESCE(r.model, 'unrouted')
                    WHEN 'provider' THEN COALESCE(r.provider, 'unrouted')
                    WHEN 'requested_model' THEN COALESCE(r.requested_model, r.model, 'unrouted')
                    WHEN 'status' THEN r.status WHEN 'user' THEN r.user_id
                    WHEN 'client_kind' THEN r.client_kind WHEN 'billing_source' THEN r.billing_source
                    WHEN 'session' THEN COALESCE(r.session_id, r.client_session_id, '')
                    WHEN 'context' THEN r.context_id WHEN 'trace' THEN COALESCE(r.trace_id, '')
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM r.created_at)::int::text
                    WHEN 'request_kind' THEN r.request_kind
                    WHEN 'client_session' THEN COALESCE(r.client_session_id, '') ELSE ''
                END AS "key!",
                CASE $15::text WHEN 'model' THEN COALESCE(r.model, 'unrouted')
                    WHEN 'provider' THEN COALESCE(r.provider, 'unrouted')
                    WHEN 'requested_model' THEN COALESCE(r.requested_model, r.model, 'unrouted')
                    WHEN 'status' THEN r.status WHEN 'user' THEN r.user_id
                    WHEN 'client_kind' THEN r.client_kind WHEN 'billing_source' THEN r.billing_source
                    WHEN 'session' THEN COALESCE(r.session_id, r.client_session_id, '')
                    WHEN 'context' THEN r.context_id WHEN 'trace' THEN COALESCE(r.trace_id, '')
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM r.created_at)::int::text
                    WHEN 'request_kind' THEN r.request_kind
                    WHEN 'client_session' THEN COALESCE(r.client_session_id, '') ELSE ''
                END AS "sub_key!",
                COUNT(*)::bigint AS "requests!",
                COUNT(*) FILTER (WHERE r.status IN ('failed', 'rejected'))::bigint AS "errors!",
                COALESCE(SUM(r.input_tokens), 0)::bigint AS "input_tokens!",
                COALESCE(SUM(r.output_tokens), 0)::bigint AS "output_tokens!",
                COALESCE(SUM(r.cache_read_tokens), 0)::bigint AS "cache_read_tokens!",
                COALESCE(SUM(r.cache_creation_tokens), 0)::bigint AS "cache_creation_tokens!",
                COALESCE(SUM(r.reasoning_tokens), 0)::bigint AS "reasoning_tokens!",
                COALESCE(SUM(COALESCE(r.tokens_used, COALESCE(r.input_tokens, 0)
                    + COALESCE(r.output_tokens, 0) + COALESCE(r.cache_read_tokens, 0)
                    + COALESCE(r.cache_creation_tokens, 0))), 0)::bigint AS "total_tokens!",
                COALESCE(SUM(r.cost_microdollars), 0)::bigint AS "cost_microdollars!",
                COUNT(DISTINCT r.user_id)::bigint AS "distinct_users!",
                COUNT(DISTINCT COALESCE(r.session_id, r.client_session_id))::bigint AS "distinct_sessions!",
                COUNT(DISTINCT r.context_id)::bigint AS "distinct_contexts!",
                COUNT(DISTINCT r.trace_id)::bigint AS "distinct_traces!",
                COUNT(DISTINCT r.model)::bigint AS "distinct_models!",
                (percentile_cont(0.5) WITHIN GROUP (ORDER BY r.latency_ms))::float8 AS p50_latency_ms,
                (percentile_cont(0.95) WITHIN GROUP (ORDER BY r.latency_ms))::float8 AS p95_latency_ms,
                (percentile_cont(0.99) WITHIN GROUP (ORDER BY r.latency_ms))::float8 AS p99_latency_ms,
                COALESCE(SUM(r.latency_ms), 0)::bigint AS "total_latency_ms!",
                AVG(r.latency_ms)::float8 AS avg_latency_ms,
                MIN(r.created_at) AS first_at,
                MAX(r.created_at) AS last_at
            FROM ai_requests r
            WHERE ($1::timestamptz IS NULL OR r.created_at >= $1)
              AND ($2::timestamptz IS NULL OR r.created_at < $2)
              AND ($3::text[] IS NULL OR r.user_id = ANY($3))
              AND (NOT $4::bool OR r.traffic = 'production')
              AND ($5::text IS NULL OR r.session_id = $5 OR r.client_session_id = $5)
              AND ($6::text IS NULL OR r.context_id = $6) AND ($7::text IS NULL OR r.trace_id = $7)
              AND ($8::text[] IS NULL OR r.status = ANY($8)) AND ($9::text IS NULL OR r.actor_kind = $9)
              AND ($10::text IS NULL OR r.actor_id = $10) AND ($11::text IS NULL OR r.actor_kind <> $11)
              AND ($12::text IS NULL OR r.model = $12) AND ($13::text IS NULL OR r.provider = $13)
            GROUP BY 1, 2
            ORDER BY SUM(r.cost_microdollars) DESC, COUNT(*) DESC, 1, 2
            LIMIT $16
            "#,
            b.since,
            b.until,
            b.user_ids as _,
            b.production_only,
            b.session_id as _,
            b.context_id as _,
            b.trace_id as _,
            b.statuses.as_deref() as _,
            b.actor_kind,
            b.actor_id,
            b.exclude_actor_kind,
            b.model,
            b.provider,
            by.map(AiRequestDimension::as_str),
            then_by.map(AiRequestDimension::as_str),
            limit
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one query! literal over the thirteen shared filter binds"
    )]
    pub async fn series(
        &self,
        filter: &AiRequestFilter,
        bucket: TimeBucket,
        by: Option<AiRequestDimension>,
    ) -> Result<Vec<AiRequestSeriesPoint>, RepositoryError> {
        let b = FilterBinds::of(filter);
        sqlx::query_as!(
            AiRequestSeriesPoint,
            r#"
            WITH spine AS (
                SELECT generate_series(
                    date_trunc($14::text, $1::timestamptz),
                    date_trunc($14::text, COALESCE($2::timestamptz, now())),
                    ('1 ' || $14::text)::interval
                ) AS bucket_start
                WHERE $1::timestamptz IS NOT NULL
            ),
            agg AS (
                SELECT
                    date_trunc($14::text, r.created_at) AS bucket_start,
                    CASE $15::text WHEN 'model' THEN COALESCE(r.model, 'unrouted')
                    WHEN 'provider' THEN COALESCE(r.provider, 'unrouted')
                    WHEN 'requested_model' THEN COALESCE(r.requested_model, r.model, 'unrouted')
                    WHEN 'status' THEN r.status WHEN 'user' THEN r.user_id
                    WHEN 'client_kind' THEN r.client_kind WHEN 'billing_source' THEN r.billing_source
                    WHEN 'session' THEN COALESCE(r.session_id, r.client_session_id, '')
                    WHEN 'context' THEN r.context_id WHEN 'trace' THEN COALESCE(r.trace_id, '')
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM r.created_at)::int::text
                    WHEN 'request_kind' THEN r.request_kind
                    WHEN 'client_session' THEN COALESCE(r.client_session_id, '') ELSE ''
                END AS key,
                    COUNT(*) AS requests,
                    COUNT(*) FILTER (WHERE r.status IN ('failed', 'rejected')) AS errors,
                    SUM(r.input_tokens) AS input_tokens,
                    SUM(r.output_tokens) AS output_tokens,
                    SUM(COALESCE(r.tokens_used, COALESCE(r.input_tokens, 0)
                        + COALESCE(r.output_tokens, 0) + COALESCE(r.cache_read_tokens, 0)
                        + COALESCE(r.cache_creation_tokens, 0))) AS total_tokens,
                    SUM(r.cost_microdollars) AS cost_microdollars,
                    COUNT(DISTINCT r.user_id) AS active_users
                FROM ai_requests r
                WHERE ($1::timestamptz IS NULL OR r.created_at >= $1)
              AND ($2::timestamptz IS NULL OR r.created_at < $2)
              AND ($3::text[] IS NULL OR r.user_id = ANY($3))
              AND (NOT $4::bool OR r.traffic = 'production')
              AND ($5::text IS NULL OR r.session_id = $5 OR r.client_session_id = $5)
              AND ($6::text IS NULL OR r.context_id = $6) AND ($7::text IS NULL OR r.trace_id = $7)
              AND ($8::text[] IS NULL OR r.status = ANY($8)) AND ($9::text IS NULL OR r.actor_kind = $9)
              AND ($10::text IS NULL OR r.actor_id = $10) AND ($11::text IS NULL OR r.actor_kind <> $11)
              AND ($12::text IS NULL OR r.model = $12) AND ($13::text IS NULL OR r.provider = $13)
                GROUP BY 1, 2
            )
            SELECT
                COALESCE(a.bucket_start, s.bucket_start) AS "bucket_start!",
                COALESCE(a.key, '') AS "key!",
                COALESCE(a.requests, 0)::bigint AS "requests!",
                COALESCE(a.errors, 0)::bigint AS "errors!",
                COALESCE(a.input_tokens, 0)::bigint AS "input_tokens!",
                COALESCE(a.output_tokens, 0)::bigint AS "output_tokens!",
                COALESCE(a.total_tokens, 0)::bigint AS "total_tokens!",
                COALESCE(a.cost_microdollars, 0)::bigint AS "cost_microdollars!",
                COALESCE(a.active_users, 0)::bigint AS "active_users!"
            FROM agg a
            FULL JOIN spine s ON s.bucket_start = a.bucket_start
            ORDER BY 1, 2
            "#,
            b.since,
            b.until,
            b.user_ids as _,
            b.production_only,
            b.session_id as _,
            b.context_id as _,
            b.trace_id as _,
            b.statuses.as_deref() as _,
            b.actor_kind,
            b.actor_id,
            b.exclude_actor_kind,
            b.model,
            b.provider,
            bucket.as_str(),
            by.map(AiRequestDimension::as_str)
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one query! literal over the thirteen shared filter binds"
    )]
    pub async fn split_series(
        &self,
        filter: &AiRequestFilter,
        buckets: i32,
    ) -> Result<Vec<AiRequestSeriesPoint>, RepositoryError> {
        let since = filter.since.ok_or_else(|| {
            RepositoryError::invalid_argument("since", "a split series needs a window start")
        })?;
        let mut b = FilterBinds::of(filter);
        b.since = Some(since);
        b.until = Some(filter.until.unwrap_or_else(Utc::now));
        sqlx::query_as!(
            AiRequestSeriesPoint,
            r#"
            WITH edges AS (
                SELECT i, $1::timestamptz + ($2::timestamptz - $1::timestamptz) * i / $14::int
                    AS bucket_start
                FROM generate_series(0, $14::int - 1) AS i
            ),
            agg AS (
                SELECT
                    LEAST(GREATEST(width_bucket(
                        EXTRACT(EPOCH FROM r.created_at)::float8,
                        EXTRACT(EPOCH FROM $1::timestamptz)::float8,
                        EXTRACT(EPOCH FROM $2::timestamptz)::float8,
                        $14::int
                    ), 1), $14::int) - 1 AS i,
                    COUNT(*) AS requests,
                    COUNT(*) FILTER (WHERE r.status IN ('failed', 'rejected')) AS errors,
                    SUM(r.input_tokens) AS input_tokens,
                    SUM(r.output_tokens) AS output_tokens,
                    SUM(COALESCE(r.tokens_used, COALESCE(r.input_tokens, 0)
                        + COALESCE(r.output_tokens, 0) + COALESCE(r.cache_read_tokens, 0)
                        + COALESCE(r.cache_creation_tokens, 0))) AS total_tokens,
                    SUM(r.cost_microdollars) AS cost_microdollars,
                    COUNT(DISTINCT r.user_id) AS active_users
                FROM ai_requests r
            WHERE ($1::timestamptz IS NULL OR r.created_at >= $1)
              AND ($2::timestamptz IS NULL OR r.created_at < $2)
              AND ($3::text[] IS NULL OR r.user_id = ANY($3))
              AND (NOT $4::bool OR r.traffic = 'production')
              AND ($5::text IS NULL OR r.session_id = $5 OR r.client_session_id = $5)
              AND ($6::text IS NULL OR r.context_id = $6) AND ($7::text IS NULL OR r.trace_id = $7)
              AND ($8::text[] IS NULL OR r.status = ANY($8)) AND ($9::text IS NULL OR r.actor_kind = $9)
              AND ($10::text IS NULL OR r.actor_id = $10) AND ($11::text IS NULL OR r.actor_kind <> $11)
              AND ($12::text IS NULL OR r.model = $12) AND ($13::text IS NULL OR r.provider = $13)
                GROUP BY 1
            )
            SELECT
                e.bucket_start AS "bucket_start!",
                '' AS "key!",
                COALESCE(a.requests, 0)::bigint AS "requests!",
                COALESCE(a.errors, 0)::bigint AS "errors!",
                COALESCE(a.input_tokens, 0)::bigint AS "input_tokens!",
                COALESCE(a.output_tokens, 0)::bigint AS "output_tokens!",
                COALESCE(a.total_tokens, 0)::bigint AS "total_tokens!",
                COALESCE(a.cost_microdollars, 0)::bigint AS "cost_microdollars!",
                COALESCE(a.active_users, 0)::bigint AS "active_users!"
            FROM edges e
            LEFT JOIN agg a ON a.i = e.i
            ORDER BY e.i
            "#,
            b.since,
            b.until,
            b.user_ids as _,
            b.production_only,
            b.session_id as _,
            b.context_id as _,
            b.trace_id as _,
            b.statuses.as_deref() as _,
            b.actor_kind,
            b.actor_id,
            b.exclude_actor_kind,
            b.model,
            b.provider,
            buckets.max(1)
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn list(
        &self,
        filter: &AiRequestFilter,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<AiRequestRow>, RepositoryError> {
        let b = FilterBinds::of(filter);
        sqlx::query_as!(
            AiRequestRow,
            r#"
            SELECT
                r.id AS "id: AiRequestId",
                r.request_id,
                r.user_id AS "user_id: UserId",
                r.session_id AS "session_id: SessionId",
                r.client_session_id AS "client_session_id: ClientSessionId",
                r.context_id AS "context_id: ContextId",
                r.trace_id AS "trace_id: TraceId",
                r.provider,
                r.model,
                r.requested_model,
                r.status AS "status: RequestStatus",
                r.client_kind,
                r.actor_kind,
                r.actor_id,
                r.input_tokens,
                r.output_tokens,
                r.cache_read_tokens,
                r.cache_creation_tokens,
                r.reasoning_tokens,
                r.tokens_used,
                r.max_tokens,
                r.cost_microdollars,
                r.latency_ms,
                r.upstream_latency_ms,
                r.is_streaming,
                r.request_kind,
                r.route_match,
                r.finish_reason,
                r.error_message,
                r.created_at,
                r.completed_at
            FROM ai_requests r
            WHERE ($1::timestamptz IS NULL OR r.created_at >= $1)
              AND ($2::timestamptz IS NULL OR r.created_at < $2)
              AND ($3::text[] IS NULL OR r.user_id = ANY($3))
              AND (NOT $4::bool OR r.traffic = 'production')
              AND ($5::text IS NULL OR r.session_id = $5 OR r.client_session_id = $5)
              AND ($6::text IS NULL OR r.context_id = $6) AND ($7::text IS NULL OR r.trace_id = $7)
              AND ($8::text[] IS NULL OR r.status = ANY($8)) AND ($9::text IS NULL OR r.actor_kind = $9)
              AND ($10::text IS NULL OR r.actor_id = $10) AND ($11::text IS NULL OR r.actor_kind <> $11)
              AND ($12::text IS NULL OR r.model = $12) AND ($13::text IS NULL OR r.provider = $13)
            ORDER BY r.created_at DESC, r.id DESC
            LIMIT $14 OFFSET $15
            "#,
            b.since,
            b.until,
            b.user_ids as _,
            b.production_only,
            b.session_id as _,
            b.context_id as _,
            b.trace_id as _,
            b.statuses.as_deref() as _,
            b.actor_kind,
            b.actor_id,
            b.exclude_actor_kind,
            b.model,
            b.provider,
            limit,
            offset
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn latency_histogram(
        &self,
        filter: &AiRequestFilter,
        edges_ms: &[f64],
    ) -> Result<Vec<LatencyBucket>, RepositoryError> {
        let b = FilterBinds::of(filter);
        sqlx::query_as!(
            LatencyBucket,
            r#"
            SELECT
                width_bucket(r.latency_ms::float8, $14::float8[]) AS "bucket!",
                COUNT(*)::bigint AS "count!"
            FROM ai_requests r
            WHERE ($1::timestamptz IS NULL OR r.created_at >= $1)
              AND ($2::timestamptz IS NULL OR r.created_at < $2)
              AND ($3::text[] IS NULL OR r.user_id = ANY($3))
              AND (NOT $4::bool OR r.traffic = 'production')
              AND ($5::text IS NULL OR r.session_id = $5 OR r.client_session_id = $5)
              AND ($6::text IS NULL OR r.context_id = $6) AND ($7::text IS NULL OR r.trace_id = $7)
              AND ($8::text[] IS NULL OR r.status = ANY($8)) AND ($9::text IS NULL OR r.actor_kind = $9)
              AND ($10::text IS NULL OR r.actor_id = $10) AND ($11::text IS NULL OR r.actor_kind <> $11)
              AND ($12::text IS NULL OR r.model = $12) AND ($13::text IS NULL OR r.provider = $13)
              AND r.latency_ms IS NOT NULL
            GROUP BY 1
            ORDER BY 1
            "#,
            b.since,
            b.until,
            b.user_ids as _,
            b.production_only,
            b.session_id as _,
            b.context_id as _,
            b.trace_id as _,
            b.statuses.as_deref() as _,
            b.actor_kind,
            b.actor_id,
            b.exclude_actor_kind,
            b.model,
            b.provider,
            edges_ms
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }
}
