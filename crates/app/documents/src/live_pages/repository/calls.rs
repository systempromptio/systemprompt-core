//! The rows a call leaves: one-shot approvals, cached reads and the audit.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
// JSON: MCP-protocol boundary, a cached tool result is schema-less.
use serde_json::Value;
use sqlx::PgPool;
use systemprompt_identifiers::{DocumentId, McpServerId, UserId};

use crate::live_pages::{ApprovalKey, CachedCall, CallKey, CallPath, ToolCallAudit};

pub(super) async fn insert_approval(
    pool: &PgPool,
    approval: &ApprovalKey,
    expires_at: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    let call = &approval.call;
    sqlx::query!(
        r#"WITH expired AS (
               DELETE FROM live_page_approvals WHERE expires_at <= CURRENT_TIMESTAMP
           )
           INSERT INTO live_page_approvals
                (id, user_id, document_id, server, tool, input_hash, expires_at)
           VALUES ($1, $2, $3::text::uuid, $4, $5, $6, $7)"#,
        approval.id,
        &call.user as _,
        &call.document as _,
        &call.server as _,
        &call.tool as _,
        call.input_hash,
        expires_at,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn delete_approval(
    pool: &PgPool,
    approval: &ApprovalKey,
) -> Result<bool, sqlx::Error> {
    let call = &approval.call;
    let spent = sqlx::query!(
        r#"DELETE FROM live_page_approvals
            WHERE id = $1 AND user_id = $2 AND document_id = $3::text::uuid
              AND server = $4 AND tool = $5 AND input_hash = $6
              AND expires_at > CURRENT_TIMESTAMP"#,
        approval.id,
        &call.user as _,
        &call.document as _,
        &call.server as _,
        &call.tool as _,
        call.input_hash,
    )
    .execute(pool)
    .await?;
    Ok(spent.rows_affected() == 1)
}

pub(super) async fn find_cached_call(
    pool: &PgPool,
    key: &CallKey,
) -> Result<Option<CachedCall>, sqlx::Error> {
    sqlx::query_as!(
        CachedCall,
        r#"SELECT result, stored_at
             FROM live_page_call_cache
            WHERE user_id = $1 AND document_id = $2::text::uuid
              AND server = $3 AND tool = $4 AND input_hash = $5
              AND expires_at > CURRENT_TIMESTAMP"#,
        &key.user as _,
        &key.document as _,
        &key.server as _,
        &key.tool as _,
        key.input_hash,
    )
    .fetch_optional(pool)
    .await
}

pub(super) async fn set_cached_call(
    pool: &PgPool,
    key: &CallKey,
    // JSON: MCP-protocol boundary, a tool's result is schema-less.
    result: &Value,
    expires_at: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"WITH expired AS (
               DELETE FROM live_page_call_cache
                WHERE user_id = $1 AND expires_at <= CURRENT_TIMESTAMP
                  AND NOT (document_id = $2::text::uuid AND server = $3
                           AND tool = $4 AND input_hash = $5)
           )
           INSERT INTO live_page_call_cache
                (user_id, document_id, server, tool, input_hash, result, stored_at, expires_at)
           VALUES ($1, $2::text::uuid, $3, $4, $5, $6, CURRENT_TIMESTAMP, $7)
           ON CONFLICT (user_id, document_id, server, tool, input_hash) DO UPDATE
              SET result = EXCLUDED.result,
                  stored_at = EXCLUDED.stored_at,
                  expires_at = EXCLUDED.expires_at"#,
        &key.user as _,
        &key.document as _,
        &key.server as _,
        &key.tool as _,
        key.input_hash,
        result,
        expires_at,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn delete_cached_calls(
    pool: &PgPool,
    user: &UserId,
    document: &DocumentId,
    server: Option<&McpServerId>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"DELETE FROM live_page_call_cache
            WHERE user_id = $1 AND document_id = $2::text::uuid
              AND ($3::text IS NULL OR server = $3)"#,
        user as _,
        document as _,
        server as _,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn insert_tool_call(
    pool: &PgPool,
    audit: &ToolCallAudit,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"INSERT INTO live_page_tool_calls
                (user_id, document_id, server, tool, outcome, duration_ms, input_hash, path)
           VALUES ($1, $2::text::uuid, $3, $4, $5, $6, $7, $8)"#,
        &audit.user as _,
        &audit.document as _,
        &audit.server as _,
        &audit.tool as _,
        audit.outcome,
        audit.duration_ms,
        audit.input_hash.as_deref(),
        audit.path.map(CallPath::as_str),
    )
    .execute(pool)
    .await?;
    Ok(())
}
