//! Repository for stored AI request/response payloads.
//!
//! Offered tool lists are filed under their canonical-JSON digest and the
//! payload row points at it. The digest is computed by Postgres from the
//! JSONB text, so two clients sending the same catalogue with different key
//! order or whitespace share one row.
//!
//! The catalogue insert is `ON CONFLICT DO NOTHING`, never `DO UPDATE`: these
//! writes run inside the admission transaction, and an update of an existing
//! row would hold its row lock until that transaction commits, serialising
//! every admission that carries the same tool list. The payload row's foreign
//! key only takes a shared `FOR KEY SHARE` lock on the catalogue row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgPool;
use std::sync::Arc;
use systemprompt_database::DbPool;
use systemprompt_identifiers::AiRequestId;
use systemprompt_models::text::{json_without_nul, without_nul};
use systemprompt_traits::RepositoryError;

#[must_use]
#[derive(Debug, Clone)]
pub struct AiRequestPayloadRepository {
    pool: Arc<PgPool>,
    write_pool: Arc<PgPool>,
}

#[derive(Debug, Clone)]
pub struct AiRequestPayload {
    pub ai_request_id: AiRequestId,
    // JSON: raw provider request body JSONB — verbatim upstream wire payload.
    pub request_body: Option<Value>,
    // JSON: raw provider response body JSONB — verbatim upstream wire payload.
    pub response_body: Option<Value>,
    pub request_excerpt: Option<String>,
    pub response_excerpt: Option<String>,
    pub request_truncated: bool,
    pub response_truncated: bool,
    pub request_bytes: Option<i32>,
    pub response_bytes: Option<i32>,
    pub request_body_sha256: Option<String>,
    pub prepared_body_sha256: Option<String>,
    // JSON: JSONB `prepared_tools` — tool definitions in the upstream
    // provider's wire shape.
    pub prepared_tools: Option<Value>,
    pub response_body_sha256: Option<String>,
}

/// The tool schemas one request carried.
///
/// The client's offered `tools` array, the one the gateway sent upstream in
/// the provider's wire shape, and the request-body accounting that says how
/// much of the raw body was kept.
#[derive(Debug, Clone)]
pub struct PreparedPayload {
    pub request_body_sha256: Option<String>,
    pub prepared_body_sha256: Option<String>,
    pub request_bytes: Option<i32>,
    pub request_truncated: bool,
    // JSON: JSONB `offered_tools` — tool definitions as the client offered
    // them.
    pub offered_tools: Option<Value>,
    // JSON: JSONB `prepared_tools` — tool definitions in the upstream
    // provider's wire shape.
    pub prepared_tools: Option<Value>,
}

impl AiRequestPayloadRepository {
    // Why: the payload row stays (excerpts, hashes, sizes are the audit
    // trail); only the raw bodies, the bulk of the table, are released.
    pub async fn release_bodies_before(
        &self,
        cutoff: DateTime<Utc>,
        batch: i64,
    ) -> Result<u64, RepositoryError> {
        let result = sqlx::query!(
            "UPDATE ai_request_payloads SET request_body = NULL, response_body = NULL, updated_at = NOW() \
             WHERE ctid = ANY(ARRAY(SELECT ctid FROM ai_request_payloads WHERE created_at < $1 \
             AND (request_body IS NOT NULL OR response_body IS NOT NULL) LIMIT $2))",
            cutoff,
            batch
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(result.rows_affected())
    }

    pub fn new(db: &DbPool) -> Self {
        let pool = db.pool();
        let write_pool = db.write_pool();
        Self { pool, write_pool }
    }

    pub async fn upsert_request(
        &self,
        ai_request_id: &AiRequestId,
        params: UpsertPayloadParams<'_>,
    ) -> Result<(), RepositoryError> {
        upsert_request_with(self.write_pool.as_ref(), ai_request_id, params).await
    }

    // JSON: JSONB `offered_tools` — tool definitions as the client offered
    // them.
    pub async fn upsert_offered_tools(
        &self,
        ai_request_id: &AiRequestId,
        offered_tools: &Value,
    ) -> Result<(), RepositoryError> {
        upsert_offered_tools_with(self.write_pool.as_ref(), ai_request_id, offered_tools).await
    }

    // JSON: JSONB `prepared_tools` — tool definitions in the upstream
    // provider's wire shape.
    pub async fn upsert_prepared(
        &self,
        ai_request_id: &AiRequestId,
        sha256: &str,
        tools: Option<&Value>,
    ) -> Result<(), RepositoryError> {
        upsert_prepared_with(self.write_pool.as_ref(), ai_request_id, sha256, tools).await
    }

    pub async fn find_prepared(
        &self,
        ai_request_id: &AiRequestId,
    ) -> Result<Option<PreparedPayload>, RepositoryError> {
        let row = sqlx::query_as!(
            PreparedPayload,
            r#"
            SELECT p.request_body_sha256, p.prepared_body_sha256, p.request_bytes,
                   p.request_truncated AS "request_truncated!", o.tools AS offered_tools, c.tools AS prepared_tools
            FROM ai_request_payloads p
            LEFT JOIN ai_tool_catalogs o ON o.sha256 = p.offered_tools_sha256
            LEFT JOIN ai_tool_catalogs c ON c.sha256 = p.prepared_tools_sha256
            WHERE p.ai_request_id = $1
            "#,
            ai_request_id as _
        )
        .fetch_optional(self.pool.as_ref())
        .await?;
        Ok(row)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UpsertPayloadParams<'a> {
    // JSON: raw provider request/response body JSONB — verbatim upstream wire
    // payload.
    pub body: Option<&'a Value>,
    pub excerpt: Option<&'a str>,
    pub truncated: bool,
    pub bytes: Option<i32>,
    pub sha256: Option<&'a str>,
}

pub(crate) async fn upsert_request_with<'e, E>(
    executor: E,
    ai_request_id: &AiRequestId,
    params: UpsertPayloadParams<'_>,
) -> Result<(), RepositoryError>
where
    E: sqlx::PgExecutor<'e>,
{
    let body = params.body.map(json_without_nul);
    let excerpt = params.excerpt.map(without_nul);
    sqlx::query!(
        r#"
            INSERT INTO ai_request_payloads (
                ai_request_id, request_body, request_excerpt,
                request_truncated, request_bytes, request_body_sha256,
                created_at, updated_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
            ON CONFLICT (ai_request_id) DO UPDATE
            SET request_body = EXCLUDED.request_body,
                request_excerpt = EXCLUDED.request_excerpt,
                request_truncated = EXCLUDED.request_truncated,
                request_bytes = EXCLUDED.request_bytes,
                request_body_sha256 = EXCLUDED.request_body_sha256,
                updated_at = CURRENT_TIMESTAMP
            "#,
        ai_request_id as _,
        body.as_deref(),
        excerpt.as_deref(),
        params.truncated,
        params.bytes,
        params.sha256
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub(crate) async fn upsert_offered_tools_with<'e, E>(
    executor: E,
    ai_request_id: &AiRequestId,
    // JSON: client tool definitions, stored verbatim as JSONB.
    offered_tools: &Value,
) -> Result<(), RepositoryError>
where
    E: sqlx::PgExecutor<'e>,
{
    let offered_tools = json_without_nul(offered_tools);
    sqlx::query!(
        r#"
            WITH catalog AS (
                SELECT encode(sha256(convert_to($2::jsonb::text, 'UTF8')), 'hex') AS sha256
            ), inserted AS (
                INSERT INTO ai_tool_catalogs (sha256, tools)
                SELECT catalog.sha256, $2 FROM catalog
                ON CONFLICT (sha256) DO NOTHING
            ), flagged AS (
                UPDATE ai_requests SET has_offered_tools = TRUE
                WHERE id = $1 AND has_offered_tools IS DISTINCT FROM TRUE
            )
            INSERT INTO ai_request_payloads (
                ai_request_id, offered_tools_sha256, created_at, updated_at
            )
            SELECT $1, catalog.sha256, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP FROM catalog
            ON CONFLICT (ai_request_id) DO UPDATE
            SET offered_tools_sha256 = EXCLUDED.offered_tools_sha256,
                updated_at = CURRENT_TIMESTAMP
            "#,
        ai_request_id as _,
        offered_tools.as_ref()
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub(crate) async fn upsert_prepared_with<'e, E>(
    executor: E,
    ai_request_id: &AiRequestId,
    sha256: &str,
    // JSON: client tool definitions, stored verbatim as JSONB.
    tools: Option<&Value>,
) -> Result<(), RepositoryError>
where
    E: sqlx::PgExecutor<'e>,
{
    let tools = tools.map(json_without_nul);
    sqlx::query!(
        r#"
            WITH catalog AS (
                SELECT encode(sha256(convert_to($3::jsonb::text, 'UTF8')), 'hex') AS sha256
                WHERE $3::jsonb IS NOT NULL
            ), inserted AS (
                INSERT INTO ai_tool_catalogs (sha256, tools)
                SELECT catalog.sha256, $3 FROM catalog
                ON CONFLICT (sha256) DO NOTHING
            )
            INSERT INTO ai_request_payloads (
                ai_request_id, prepared_body_sha256, prepared_tools_sha256, created_at, updated_at
            )
            VALUES ($1, $2, (SELECT sha256 FROM catalog), CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
            ON CONFLICT (ai_request_id) DO UPDATE
            SET prepared_body_sha256 = EXCLUDED.prepared_body_sha256,
                prepared_tools_sha256 = EXCLUDED.prepared_tools_sha256,
                updated_at = CURRENT_TIMESTAMP
            "#,
        ai_request_id as _,
        sha256,
        tools.as_deref()
    )
    .execute(executor)
    .await?;
    Ok(())
}
