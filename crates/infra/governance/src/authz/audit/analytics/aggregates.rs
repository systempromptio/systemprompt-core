//! Aggregates and time series of [`DecisionAnalyticsRepository`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::analytics::TimeBucket;
use systemprompt_models::errors::RepositoryError;

use super::{
    DecisionAggregate, DecisionAnalyticsRepository, DecisionDimension, DecisionFilter,
    DecisionSeriesPoint, decision_tags,
};

impl DecisionAnalyticsRepository {
    pub async fn aggregate(
        &self,
        filter: &DecisionFilter,
        by: Option<DecisionDimension>,
        then_by: Option<DecisionDimension>,
        limit: i64,
    ) -> Result<Vec<DecisionAggregate>, RepositoryError> {
        let decisions = decision_tags(filter);
        sqlx::query_as!(
            DecisionAggregate,
            r#"
            SELECT
                CASE $12::text WHEN 'policy' THEN g.policy WHEN 'decision' THEN g.decision
                    WHEN 'tool' THEN g.tool_name WHEN 'user' THEN g.user_id
                    WHEN 'agent' THEN COALESCE(g.agent_id, '')
                    WHEN 'agent_scope' THEN COALESCE(g.agent_scope, '')
                    WHEN 'plugin' THEN COALESCE(g.plugin_id, '') WHEN 'session' THEN g.session_id
                    WHEN 'trace' THEN COALESCE(g.trace_id, '') WHEN 'context' THEN g.context_id
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM g.created_at)::int::text ELSE ''
                END AS "key!",
                CASE $13::text WHEN 'policy' THEN g.policy WHEN 'decision' THEN g.decision
                    WHEN 'tool' THEN g.tool_name WHEN 'user' THEN g.user_id
                    WHEN 'agent' THEN COALESCE(g.agent_id, '')
                    WHEN 'agent_scope' THEN COALESCE(g.agent_scope, '')
                    WHEN 'plugin' THEN COALESCE(g.plugin_id, '') WHEN 'session' THEN g.session_id
                    WHEN 'trace' THEN COALESCE(g.trace_id, '') WHEN 'context' THEN g.context_id
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM g.created_at)::int::text ELSE ''
                END AS "sub_key!",
                COUNT(*)::bigint AS "total!",
                COUNT(*) FILTER (WHERE g.decision = 'allow')::bigint AS "allowed!",
                COUNT(*) FILTER (WHERE g.decision = 'warn')::bigint AS "warned!",
                COUNT(*) FILTER (WHERE g.decision = 'deny')::bigint AS "denied!",
                COUNT(*) FILTER (WHERE g.decision = 'pending')::bigint AS "pending!",
                COUNT(*) FILTER (WHERE g.decision = 'deny' AND g.policy = 'secret_scan')::bigint AS "secret_denied!",
                COUNT(*) FILTER (WHERE g.decision = 'deny' AND g.policy = 'agent_scope')::bigint AS "scope_denied!",
                COUNT(DISTINCT g.user_id)::bigint AS "distinct_users!",
                COUNT(DISTINCT g.tool_name)::bigint AS "distinct_tools!",
                COUNT(DISTINCT g.session_id)::bigint AS "distinct_sessions!",
                MIN(g.created_at) AS first_at,
                MAX(g.created_at) AS last_at
            FROM governance_decisions g
            WHERE ($1::timestamptz IS NULL OR g.created_at >= $1)
              AND ($2::timestamptz IS NULL OR g.created_at < $2)
              AND ($3::text[] IS NULL OR g.user_id = ANY($3))
              AND ($4::text[] IS NULL OR g.session_id = ANY($4))
              AND ($5::text IS NULL OR g.context_id = $5) AND ($6::text IS NULL OR g.trace_id = $6)
              AND ($7::text[] IS NULL OR g.decision = ANY($7)) AND ($8::text IS NULL OR g.policy = $8)
              AND ($9::text IS NULL OR g.tool_name = $9) AND ($10::text IS NULL OR g.agent_id = $10)
              AND ($11::text IS NULL OR g.tool_name ILIKE '%' || $11 || '%'
                   OR g.user_id ILIKE '%' || $11 || '%' OR g.reason ILIKE '%' || $11 || '%')
            GROUP BY 1, 2
            ORDER BY COUNT(*) DESC, 1, 2
            LIMIT $14
            "#,
            filter.since,
            filter.until,
            filter.user_ids.as_deref() as _,
            filter.session_ids.as_deref() as _,
            filter.context_id.as_ref() as _,
            filter.trace_id.as_ref() as _,
            decisions.as_deref() as _,
            filter.policy.as_deref(),
            filter.tool_name.as_deref(),
            filter.agent_id.as_ref() as _,
            filter.search.as_deref(),
            by.map(DecisionDimension::as_str),
            then_by.map(DecisionDimension::as_str),
            limit
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn series(
        &self,
        filter: &DecisionFilter,
        bucket: TimeBucket,
        by: Option<DecisionDimension>,
    ) -> Result<Vec<DecisionSeriesPoint>, RepositoryError> {
        let decisions = decision_tags(filter);
        sqlx::query_as!(
            DecisionSeriesPoint,
            r#"
            WITH spine AS (
                SELECT generate_series(
                    date_trunc($12::text, $1::timestamptz),
                    date_trunc($12::text, COALESCE($2::timestamptz, now())),
                    ('1 ' || $12::text)::interval
                ) AS bucket_start
                WHERE $1::timestamptz IS NOT NULL
            ),
            agg AS (
                SELECT
                    date_trunc($12::text, g.created_at) AS bucket_start,
                    CASE $13::text WHEN 'policy' THEN g.policy WHEN 'decision' THEN g.decision
                    WHEN 'tool' THEN g.tool_name WHEN 'user' THEN g.user_id
                    WHEN 'agent' THEN COALESCE(g.agent_id, '')
                    WHEN 'agent_scope' THEN COALESCE(g.agent_scope, '')
                    WHEN 'plugin' THEN COALESCE(g.plugin_id, '') WHEN 'session' THEN g.session_id
                    WHEN 'trace' THEN COALESCE(g.trace_id, '') WHEN 'context' THEN g.context_id
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM g.created_at)::int::text ELSE ''
                END AS key,
                    COUNT(*) AS total,
                    COUNT(*) FILTER (WHERE g.decision = 'allow') AS allowed,
                    COUNT(*) FILTER (WHERE g.decision = 'warn') AS warned,
                    COUNT(*) FILTER (WHERE g.decision = 'deny') AS denied,
                    COUNT(DISTINCT g.user_id) AS distinct_users
                FROM governance_decisions g
                WHERE ($1::timestamptz IS NULL OR g.created_at >= $1)
              AND ($2::timestamptz IS NULL OR g.created_at < $2)
              AND ($3::text[] IS NULL OR g.user_id = ANY($3))
              AND ($4::text[] IS NULL OR g.session_id = ANY($4))
              AND ($5::text IS NULL OR g.context_id = $5) AND ($6::text IS NULL OR g.trace_id = $6)
              AND ($7::text[] IS NULL OR g.decision = ANY($7)) AND ($8::text IS NULL OR g.policy = $8)
              AND ($9::text IS NULL OR g.tool_name = $9) AND ($10::text IS NULL OR g.agent_id = $10)
              AND ($11::text IS NULL OR g.tool_name ILIKE '%' || $11 || '%'
                   OR g.user_id ILIKE '%' || $11 || '%' OR g.reason ILIKE '%' || $11 || '%')
                GROUP BY 1, 2
            )
            SELECT
                COALESCE(a.bucket_start, s.bucket_start) AS "bucket_start!",
                COALESCE(a.key, '') AS "key!",
                COALESCE(a.total, 0)::bigint AS "total!",
                COALESCE(a.allowed, 0)::bigint AS "allowed!",
                COALESCE(a.warned, 0)::bigint AS "warned!",
                COALESCE(a.denied, 0)::bigint AS "denied!",
                COALESCE(a.distinct_users, 0)::bigint AS "distinct_users!"
            FROM agg a
            FULL JOIN spine s ON s.bucket_start = a.bucket_start
            ORDER BY 1, 2
            "#,
            filter.since,
            filter.until,
            filter.user_ids.as_deref() as _,
            filter.session_ids.as_deref() as _,
            filter.context_id.as_ref() as _,
            filter.trace_id.as_ref() as _,
            decisions.as_deref() as _,
            filter.policy.as_deref(),
            filter.tool_name.as_deref(),
            filter.agent_id.as_ref() as _,
            filter.search.as_deref(),
            bucket.as_str(),
            by.map(DecisionDimension::as_str)
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }
}
