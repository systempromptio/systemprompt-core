//! [`ApprovalLinkRepository`]: which session a held call belongs to, the
//! owner's pending held calls, the single spend of a held allow by the
//! remote role's `tools/call` and the session's standing grant for it.
//!
//! A held allow is spent with one `UPDATE ... WHERE consumed_at IS NULL ...
//! RETURNING` that also names the session, its owner, the managed MCP server
//! and the tool (each compared exactly) and the argument digest, so two
//! concurrent sends cannot both spend it. A standing grant admits a call
//! only for the session it was given in, while that session is running or
//! awaiting approval, and only for the exact server and tool of the held call
//! whose "allow for this session" decision created it.
//!
//! A held call belongs to the session recorded on its approval row
//! (`approval_requests.context_id`), which only the instance sets: when it
//! opens the call for a session it runs, or records a device's call for the
//! session that device reported. A session's event log is never consulted
//! for the link, since a remote role or a device writes that log. Recording
//! a decision and marking held calls past their time are the governance
//! approval store's (`ApprovalRepository`), the one implementation of both.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use sqlx::PgPool;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{CallId, ContextId, McpServerId, McpToolName, UserId};

use crate::sessions::SessionsResult;

/// A held call as a role's `tools/call` is checked against it: the session
/// that holds it and that session's owner, the managed MCP server and tool
/// it was held for (none for any other engine tool), the digest of the input
/// the owner was shown, its decision (`approval_requests.status`) and
/// whether a call spent it.
#[derive(Debug, Clone)]
pub struct HeldCallRow {
    pub context_id: Option<ContextId>,
    pub requested_by: UserId,
    pub owner: Option<UserId>,
    pub mcp_server: Option<McpServerId>,
    pub mcp_tool: Option<McpToolName>,
    pub args_digest: String,
    pub status: String,
    pub consumed: bool,
}

/// One role call as the held-call ledger binds it: the session it runs in,
/// that session's owner, and the server and tool it reaches.
#[derive(Debug, Clone, Copy)]
pub struct HeldCallScope<'a> {
    pub context_id: &'a ContextId,
    pub owner: &'a UserId,
    pub server: &'a McpServerId,
    pub tool: &'a McpToolName,
}

/// A pending held call of one of the owner's sessions.
#[derive(Debug, Clone)]
pub struct PendingLink {
    pub call_id: CallId,
    pub context_id: ContextId,
}

/// What linking a held call to a session found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionLink {
    Linked,
    Already,
    HeldElsewhere,
}

#[derive(Debug, Clone)]
pub struct ApprovalLinkRepository {
    pool: Arc<PgPool>,
}

impl ApprovalLinkRepository {
    #[must_use]
    pub fn new(db: &DbPool) -> Self {
        Self {
            pool: db.write_pool(),
        }
    }

    #[must_use]
    pub const fn from_pool(pool: Arc<PgPool>) -> Self {
        Self { pool }
    }

    pub async fn find_session_of(&self, call_id: &CallId) -> SessionsResult<Option<ContextId>> {
        let context = sqlx::query_scalar!(
            r#"
            SELECT context_id AS "context_id!: ContextId" FROM approval_requests
            WHERE call_id = $1 AND context_id IS NOT NULL
            "#,
            call_id as _,
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(context)
    }

    pub async fn list_pending_for(&self, owner: &UserId) -> SessionsResult<Vec<PendingLink>> {
        let rows = sqlx::query!(
            r#"
            SELECT a.call_id AS "call_id!: CallId", a.context_id AS "context_id!: ContextId"
            FROM approval_requests a
            JOIN session_records r ON r.context_id = a.context_id
            WHERE r.user_id = $1 AND a.status = 'pending' AND a.expires_at > NOW()
            ORDER BY a.created_at, a.call_id
            "#,
            owner as _,
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| PendingLink {
                call_id: r.call_id,
                context_id: r.context_id,
            })
            .collect())
    }

    pub async fn find_held(&self, call_id: &CallId) -> SessionsResult<Option<HeldCallRow>> {
        let row = sqlx::query!(
            r#"
            SELECT a.context_id AS "context_id: ContextId",
                   a.requested_by AS "requested_by: UserId",
                   r.user_id AS "owner?: UserId",
                   a.mcp_server AS "mcp_server: McpServerId",
                   a.mcp_tool AS "mcp_tool: McpToolName",
                   a.args_digest,
                   a.status,
                   a.consumed_at IS NOT NULL AS "consumed!"
            FROM approval_requests a
            LEFT JOIN session_records r ON r.context_id = a.context_id
            WHERE a.call_id = $1
            "#,
            call_id as _,
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(row.map(|r| HeldCallRow {
            context_id: r.context_id,
            requested_by: r.requested_by,
            owner: r.owner,
            mcp_server: r.mcp_server,
            mcp_tool: r.mcp_tool,
            args_digest: r.args_digest,
            status: r.status,
            consumed: r.consumed,
        }))
    }

    pub async fn update_spent(
        &self,
        call_id: &CallId,
        scope: &HeldCallScope<'_>,
        args_digest: &str,
    ) -> SessionsResult<bool> {
        let spent = sqlx::query_scalar!(
            r#"
            UPDATE approval_requests a SET consumed_at = NOW()
            FROM session_records r
            WHERE a.call_id = $1 AND a.context_id = $2 AND r.context_id = a.context_id
              AND r.user_id = $3 AND a.requested_by = $3
              AND a.mcp_server = $4 AND a.mcp_tool = $5 AND a.args_digest = $6
              AND a.status IN ('approved', 'allowed_for_session')
              AND a.consumed_at IS NULL
            RETURNING a.call_id AS "call_id!: CallId"
            "#,
            call_id as _,
            scope.context_id as _,
            scope.owner as _,
            scope.server as _,
            scope.tool as _,
            args_digest,
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(spent.is_some())
    }

    pub async fn find_standing(&self, scope: &HeldCallScope<'_>) -> SessionsResult<bool> {
        let granted = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM session_tool_grants g
                JOIN session_records r ON r.context_id = g.context_id
                JOIN approval_requests a ON a.context_id = g.context_id AND a.tool_name = g.tool
                WHERE g.context_id = $1 AND r.user_id = $2 AND a.requested_by = $2
                  AND r.state IN ('running', 'awaiting_approval')
                  AND a.status = 'allowed_for_session'
                  AND a.mcp_server = $3 AND a.mcp_tool = $4
                  AND (g.expires_at IS NULL OR g.expires_at > NOW())
            ) AS "granted!"
            "#,
            scope.context_id as _,
            scope.owner as _,
            scope.server as _,
            scope.tool as _,
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(granted)
    }

    /// The widening a held call asks for, from its `approval_requested`
    /// event or a `widening_requested` event naming it.
    // JSON: a `PolicyWidening` as the session log carries it.
    pub async fn find_widening(
        &self,
        context_id: &ContextId,
        call_id: &CallId,
    ) -> SessionsResult<Option<serde_json::Value>> {
        let widening = sqlx::query_scalar!(
            r#"
            SELECT COALESCE(
                (SELECT event #> '{value,approval,widening}' FROM session_events
                 WHERE context_id = $1 AND custom_name = 'approval_requested'
                   AND event #>> '{value,approval,call_id}' = $2
                   AND event #> '{value,approval,widening}' IS NOT NULL
                 ORDER BY seq LIMIT 1),
                (SELECT event #> '{value,widening}' FROM session_events
                 WHERE context_id = $1 AND custom_name = 'widening_requested'
                   AND event #>> '{value,call_id}' = $2
                 ORDER BY seq LIMIT 1)
            ) AS widening
            "#,
            context_id as _,
            call_id as _,
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(widening)
    }
}
