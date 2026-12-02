//! Repository for `ai_safety_findings` rows.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use std::sync::Arc;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{AiRequestId, AiSafetyFindingId, SessionId, TraceId, UserId};
use systemprompt_models::text::without_nul;
use systemprompt_traits::{RepositoryError, SafetyFindingRollup};

#[must_use]
#[derive(Debug, Clone)]
pub struct AiSafetyFindingRepository {
    write_pool: Arc<PgPool>,
}

#[derive(Debug, Clone)]
pub struct InsertSafetyFinding<'a> {
    pub ai_request_id: &'a AiRequestId,
    pub phase: &'a str,
    pub severity: &'a str,
    pub category: &'a str,
    pub scanner: &'a str,
    pub excerpt: Option<&'a str>,
    pub blocked: bool,
}

impl AiSafetyFindingRepository {
    pub fn new(db: &DbPool) -> Self {
        let write_pool = db.write_pool();
        Self { write_pool }
    }

    pub const fn from_pool(pool: Arc<PgPool>) -> Self {
        Self { write_pool: pool }
    }

    pub async fn insert(
        &self,
        params: InsertSafetyFinding<'_>,
    ) -> Result<AiSafetyFindingId, RepositoryError> {
        let id = AiSafetyFindingId::generate();
        let excerpt = params.excerpt.map(without_nul);
        sqlx::query!(
            r#"
            INSERT INTO ai_safety_findings (
                id, ai_request_id, phase, severity, category, scanner, excerpt, blocked, created_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, CURRENT_TIMESTAMP)
            "#,
            id as _,
            params.ai_request_id as _,
            params.phase,
            params.severity,
            params.category,
            params.scanner,
            excerpt.as_deref(),
            params.blocked
        )
        .execute(self.write_pool.as_ref())
        .await?;
        Ok(id)
    }

    pub async fn insert_many(
        &self,
        findings: &[InsertSafetyFinding<'_>],
    ) -> Result<u64, RepositoryError> {
        insert_many_with(self.write_pool.as_ref(), findings).await
    }

    pub async fn list_rollup(
        &self,
        since: Option<DateTime<Utc>>,
        limit: i64,
    ) -> Result<Vec<SafetyFindingRollup>, RepositoryError> {
        let rows = sqlx::query_as!(
            SafetyFindingRollup,
            r#"
            SELECT category AS "category!", scanner AS "scanner!", severity AS "severity!",
                   phase AS "phase!", COUNT(*) AS "count!",
                   COUNT(*) FILTER (WHERE blocked) AS "blocked_count!",
                   MAX(created_at) AS "last_seen!"
            FROM ai_safety_findings
            WHERE ($1::timestamptz IS NULL OR created_at >= $1)
            GROUP BY category, scanner, severity, phase
            ORDER BY COUNT(*) DESC, MAX(created_at) DESC
            LIMIT $2
            "#,
            since,
            limit
        )
        .fetch_all(self.write_pool.as_ref())
        .await?;
        Ok(rows)
    }
}

/// The safety findings one filtered read covers, by finding time and the
/// request's user.
#[derive(Debug, Clone)]
pub struct SafetyFindingFilter {
    pub since: DateTime<Utc>,
    pub until: DateTime<Utc>,
    pub user_ids: Option<Vec<UserId>>,
    pub category: Option<String>,
    pub blocked: Option<bool>,
    pub search: Option<String>,
}

/// One finding with the request it was raised on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafetyFindingRow {
    pub id: AiSafetyFindingId,
    pub created_at: DateTime<Utc>,
    pub category: String,
    pub scanner: String,
    pub severity: String,
    pub phase: String,
    pub blocked: bool,
    pub excerpt: Option<String>,
    pub ai_request_id: AiRequestId,
    pub user_id: Option<UserId>,
    pub model: Option<String>,
    pub trace_id: Option<TraceId>,
    pub session_id: Option<SessionId>,
}

/// Counts over one filter; `categories` is the distinct category count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SafetyFindingSummary {
    pub findings: i64,
    pub blocked: i64,
    pub audited: i64,
    pub categories: i64,
    pub inbound: i64,
    pub outbound: i64,
}

impl AiSafetyFindingRepository {
    pub async fn list_filtered(
        &self,
        filter: &SafetyFindingFilter,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<SafetyFindingRow>, RepositoryError> {
        sqlx::query_as!(
            SafetyFindingRow,
            r#"
            SELECT
                f.id AS "id: AiSafetyFindingId",
                f.created_at,
                f.category,
                f.scanner,
                f.severity,
                f.phase,
                f.blocked,
                f.excerpt,
                f.ai_request_id AS "ai_request_id: AiRequestId",
                r.user_id AS "user_id?: UserId",
                r.model AS "model?",
                r.trace_id AS "trace_id?: TraceId",
                r.session_id AS "session_id?: SessionId"
            FROM ai_safety_findings f
            LEFT JOIN ai_requests r ON r.id = f.ai_request_id
            WHERE f.created_at >= $1 AND f.created_at < $2
              AND ($3::text[] IS NULL OR r.user_id = ANY($3))
              AND ($4::text IS NULL OR f.category = $4)
              AND ($5::bool IS NULL OR f.blocked = $5)
              AND ($6::text IS NULL OR f.category ILIKE '%' || $6 || '%'
                   OR f.scanner ILIKE '%' || $6 || '%' OR f.excerpt ILIKE '%' || $6 || '%'
                   OR r.user_id ILIKE '%' || $6 || '%' OR r.model ILIKE '%' || $6 || '%')
            ORDER BY f.created_at DESC, f.id DESC
            LIMIT $7 OFFSET $8
            "#,
            filter.since,
            filter.until,
            filter.user_ids.as_deref() as _,
            filter.category.as_deref(),
            filter.blocked,
            filter.search.as_deref(),
            limit,
            offset
        )
        .fetch_all(self.write_pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn list_for_requests(
        &self,
        request_ids: &[AiRequestId],
    ) -> Result<Vec<SafetyFindingRow>, RepositoryError> {
        sqlx::query_as!(
            SafetyFindingRow,
            r#"
            SELECT
                f.id AS "id: AiSafetyFindingId",
                f.created_at,
                f.category,
                f.scanner,
                f.severity,
                f.phase,
                f.blocked,
                f.excerpt,
                f.ai_request_id AS "ai_request_id: AiRequestId",
                r.user_id AS "user_id?: UserId",
                r.model AS "model?",
                r.trace_id AS "trace_id?: TraceId",
                r.session_id AS "session_id?: SessionId"
            FROM ai_safety_findings f
            LEFT JOIN ai_requests r ON r.id = f.ai_request_id
            WHERE f.ai_request_id = ANY($1)
            ORDER BY f.created_at, f.id
            "#,
            request_ids as _
        )
        .fetch_all(self.write_pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn summarize(
        &self,
        filter: &SafetyFindingFilter,
    ) -> Result<SafetyFindingSummary, RepositoryError> {
        sqlx::query_as!(
            SafetyFindingSummary,
            r#"
            SELECT
                COUNT(*)::bigint AS "findings!",
                COUNT(*) FILTER (WHERE f.blocked)::bigint AS "blocked!",
                COUNT(*) FILTER (WHERE NOT f.blocked)::bigint AS "audited!",
                COUNT(DISTINCT f.category)::bigint AS "categories!",
                COUNT(*) FILTER (WHERE f.phase IN ('request', 'request_history'))::bigint AS "inbound!",
                COUNT(*) FILTER (WHERE f.phase = 'response')::bigint AS "outbound!"
            FROM ai_safety_findings f
            LEFT JOIN ai_requests r ON r.id = f.ai_request_id
            WHERE f.created_at >= $1 AND f.created_at < $2
              AND ($3::text[] IS NULL OR r.user_id = ANY($3))
              AND ($4::text IS NULL OR f.category = $4)
              AND ($5::bool IS NULL OR f.blocked = $5)
              AND ($6::text IS NULL OR f.category ILIKE '%' || $6 || '%'
                   OR f.scanner ILIKE '%' || $6 || '%' OR f.excerpt ILIKE '%' || $6 || '%'
                   OR r.user_id ILIKE '%' || $6 || '%' OR r.model ILIKE '%' || $6 || '%')
            "#,
            filter.since,
            filter.until,
            filter.user_ids.as_deref() as _,
            filter.category.as_deref(),
            filter.blocked,
            filter.search.as_deref(),
        )
        .fetch_one(self.write_pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn list_categories(
        &self,
        filter: &SafetyFindingFilter,
    ) -> Result<Vec<String>, RepositoryError> {
        sqlx::query_scalar!(
            r#"
            SELECT f.category AS "category!"
            FROM ai_safety_findings f
            LEFT JOIN ai_requests r ON r.id = f.ai_request_id
            WHERE f.created_at >= $1 AND f.created_at < $2
              AND ($3::text[] IS NULL OR r.user_id = ANY($3))
              AND ($4::text IS NULL OR f.category = $4)
              AND ($5::bool IS NULL OR f.blocked = $5)
              AND ($6::text IS NULL OR f.category ILIKE '%' || $6 || '%'
                   OR f.scanner ILIKE '%' || $6 || '%' OR f.excerpt ILIKE '%' || $6 || '%'
                   OR r.user_id ILIKE '%' || $6 || '%' OR r.model ILIKE '%' || $6 || '%')
            GROUP BY f.category
            ORDER BY COUNT(*) DESC, f.category
            "#,
            filter.since,
            filter.until,
            filter.user_ids.as_deref() as _,
            filter.category.as_deref(),
            filter.blocked,
            filter.search.as_deref(),
        )
        .fetch_all(self.write_pool.as_ref())
        .await
        .map_err(Into::into)
    }
}

pub(crate) async fn insert_many_with<'e, E>(
    executor: E,
    findings: &[InsertSafetyFinding<'_>],
) -> Result<u64, RepositoryError>
where
    E: sqlx::PgExecutor<'e>,
{
    if findings.is_empty() {
        return Ok(0);
    }
    let mut ids = Vec::with_capacity(findings.len());
    let mut request_ids = Vec::with_capacity(findings.len());
    let mut phases = Vec::with_capacity(findings.len());
    let mut severities = Vec::with_capacity(findings.len());
    let mut categories = Vec::with_capacity(findings.len());
    let mut scanners = Vec::with_capacity(findings.len());
    let mut excerpts: Vec<Option<String>> = Vec::with_capacity(findings.len());
    let mut blocked = Vec::with_capacity(findings.len());
    for f in findings {
        ids.push(AiSafetyFindingId::generate().as_str().to_owned());
        request_ids.push(f.ai_request_id.as_str().to_owned());
        phases.push(f.phase.to_owned());
        severities.push(f.severity.to_owned());
        categories.push(f.category.to_owned());
        scanners.push(f.scanner.to_owned());
        excerpts.push(f.excerpt.map(|text| without_nul(text).into_owned()));
        blocked.push(f.blocked);
    }
    let result = sqlx::query!(
        r#"
            INSERT INTO ai_safety_findings (
                id, ai_request_id, phase, severity, category, scanner, excerpt, blocked, created_at
            )
            SELECT t.id, t.ai_request_id, t.phase, t.severity, t.category, t.scanner, t.excerpt,
                   t.blocked, CURRENT_TIMESTAMP
            FROM UNNEST(
                $1::text[], $2::text[], $3::text[], $4::text[], $5::text[], $6::text[],
                $7::text[], $8::bool[]
            ) AS t(id, ai_request_id, phase, severity, category, scanner, excerpt, blocked)
            "#,
        &ids,
        &request_ids,
        &phases,
        &severities,
        &categories,
        &scanners,
        // Why: sqlx infers `$7::text[]` as `&[String]`; `as _` keeps the
        // nullable element type so an absent excerpt stays NULL.
        excerpts.as_slice() as _,
        &blocked
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected())
}

#[async_trait::async_trait]
impl systemprompt_traits::SafetyFindingsReader for AiSafetyFindingRepository {
    async fn rollup(
        &self,
        since: Option<DateTime<Utc>>,
        limit: i64,
    ) -> Result<Vec<SafetyFindingRollup>, RepositoryError> {
        self.list_rollup(since, limit).await
    }
}
