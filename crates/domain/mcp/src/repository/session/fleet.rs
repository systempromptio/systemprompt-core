//! Per-server session reads across the fleet: liveness and principal counts,
//! and the most recent sessions bound to one server.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{McpServerId, SessionId, UserId};

use super::{McpSessionRecord, McpSessionRepository, McpSessionStatus};
use crate::error::McpDomainResult;

/// The sessions one MCP server holds: `active_sessions` by status alone,
/// `bound_sessions` active, unexpired and bound to a principal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpServerSessionCounts {
    pub server_id: McpServerId,
    pub last_activity_at: Option<DateTime<Utc>>,
    pub active_sessions: i64,
    pub bound_sessions: i64,
    pub distinct_users: i64,
}

impl McpSessionRepository {
    pub async fn list_server_session_counts(&self) -> McpDomainResult<Vec<McpServerSessionCounts>> {
        Ok(sqlx::query_as!(
            McpServerSessionCounts,
            r#"
            SELECT mcp_server_id AS "server_id!: McpServerId",
                   MAX(last_activity_at) AS last_activity_at,
                   COUNT(*) FILTER (WHERE status = 'active')::bigint AS "active_sessions!",
                   COUNT(*) FILTER (
                       WHERE user_id IS NOT NULL AND status = 'active' AND expires_at > NOW()
                   )::bigint AS "bound_sessions!",
                   COUNT(DISTINCT user_id)::bigint AS "distinct_users!"
            FROM mcp_sessions
            WHERE mcp_server_id IS NOT NULL
            GROUP BY mcp_server_id
            ORDER BY mcp_server_id
            "#
        )
        .fetch_all(&*self.write_pool)
        .await?)
    }

    pub async fn list_for_server(
        &self,
        server_id: &McpServerId,
        limit: i64,
    ) -> McpDomainResult<Vec<McpSessionRecord>> {
        let rows = sqlx::query!(
            r#"
            SELECT
                session_id as "session_id!: SessionId",
                user_id as "user_id: UserId",
                last_event_id,
                status as "status!: McpSessionStatus",
                created_at as "created_at!",
                last_activity_at as "last_activity_at!",
                expires_at as "expires_at!"
            FROM mcp_sessions
            WHERE mcp_server_id = $1
            ORDER BY last_activity_at DESC
            LIMIT $2
            "#,
            server_id.as_str(),
            limit
        )
        .fetch_all(&*self.write_pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| McpSessionRecord {
                session_id: r.session_id,
                user_id: r.user_id,
                mcp_server_id: Some(server_id.clone()),
                last_event_id: r.last_event_id,
                status: r.status,
                created_at: r.created_at,
                last_activity_at: r.last_activity_at,
                expires_at: r.expires_at,
            })
            .collect())
    }
}
