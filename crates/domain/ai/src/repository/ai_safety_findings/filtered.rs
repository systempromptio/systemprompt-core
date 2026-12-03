//! Filtered reads over `ai_safety_findings` joined to their requests.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{AiRequestId, AiSafetyFindingId, SessionId, TraceId, UserId};
use systemprompt_traits::RepositoryError;

use super::AiSafetyFindingRepository;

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
