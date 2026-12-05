//! [`ApprovalLinkRepository`] reads the session links of held calls.
//!
//! It answers which session a held call belongs to, the owner's pending held
//! calls (those of the owner's sessions and those no session holds that the
//! owner's call opened), a held call with its session's owner as a remote
//! role's `tools/call` is checked against it, and the session's standing grant
//! for it.
//!
//! A held allow is spent through governance's approval store
//! (`ApprovalRepository::update_spent`) only after `find_held` has read the
//! held call with its session's owner from `session_records`. A standing
//! grant for a managed MCP server's tool is the held call the owner allowed for
//! the session: it is found by the session, its owner and the server and tool
//! as two exact columns (`mcp_server`, `mcp_tool`), never by the governed name,
//! only when the approval decider recorded it for its requester, and only
//! until the session ends (completed, cancelled or failed; a released or idle
//! session keeps its grants). It is read with its seal, which the ledger
//! verifies before it honours the grant. A remote role's Drive write is never
//! answered by a standing grant: its owner decides each write.
//!
//! A held call belongs to the session recorded on its approval row
//! (`approval_requests.context_id`), which only the instance sets: when it
//! opens the call for a session it runs, or records a device's call for the
//! session that device reported. A session's event log is never consulted
//! for the link, since a remote role or a device writes that log. Recording
//! a decision, spending an allow and marking held calls past their time are
//! the governance approval store's (`ApprovalRepository`), the one
//! implementation of each.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use systemprompt_database::DbPool;
use systemprompt_governance::policy::ApprovalStatus;
use systemprompt_identifiers::{CallId, ContextId, McpServerId, McpToolName, UserId};
use systemprompt_models::sessions::DriveWrite;

use crate::sessions::{SessionsError, SessionsResult};

/// A held call as a role's `tools/call` is checked against it.
///
/// The session that holds it and that session's owner, the managed MCP server
/// and tool it was held for (none for any other engine tool), the digest of the
/// input the owner was shown, its decision (`approval_requests.status`, read as
/// an [`ApprovalStatus`]; a spelling outside it is refused as corrupt) and
/// whether a call spent it.
#[derive(Debug, Clone)]
pub struct HeldCallRow {
    pub context_id: Option<ContextId>,
    pub requested_by: UserId,
    pub owner: Option<UserId>,
    pub mcp_server: Option<McpServerId>,
    pub mcp_tool: Option<McpToolName>,
    pub args_digest: String,
    pub status: ApprovalStatus,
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

/// An allow for the session the approval decider recorded for its requester.
///
/// It is read with every column its seal covers so the ledger can verify it: a
/// row whose decision, holder or target was edited after it was sealed does not
/// verify.
#[derive(Debug, Clone)]
pub struct StandingAllow {
    pub call_id: CallId,
    pub status: ApprovalStatus,
    pub requested_by: UserId,
    pub context_id: ContextId,
    pub server: McpServerId,
    pub tool: McpToolName,
    pub args_digest: String,
    pub approver_id: UserId,
    pub decided_at: DateTime<Utc>,
    pub admits_until: DateTime<Utc>,
    pub seal: String,
}

/// A pending held call of the owner: one of the owner's sessions holds it, or
/// no session holds it and the owner's call was held.
#[derive(Debug, Clone)]
pub struct PendingLink {
    pub call_id: CallId,
    pub context_id: Option<ContextId>,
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
            SELECT a.call_id AS "call_id!: CallId", a.context_id AS "context_id: ContextId"
            FROM approval_requests a
            LEFT JOIN session_records r ON r.context_id = a.context_id
            WHERE a.status = 'pending' AND a.expires_at > NOW()
              AND (r.user_id = $1 OR (a.context_id IS NULL AND a.requested_by = $1))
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
        let Some(r) = row else {
            return Ok(None);
        };
        let Some(status) = ApprovalStatus::parse(&r.status) else {
            return Err(SessionsError::Corrupt {
                column: "approval_requests.status",
                value: r.status,
            });
        };
        Ok(Some(HeldCallRow {
            context_id: r.context_id,
            requested_by: r.requested_by,
            owner: r.owner,
            mcp_server: r.mcp_server,
            mcp_tool: r.mcp_tool,
            args_digest: r.args_digest,
            status,
            consumed: r.consumed,
        }))
    }

    pub async fn find_standing(
        &self,
        scope: &HeldCallScope<'_>,
    ) -> SessionsResult<Vec<StandingAllow>> {
        if DriveWrite::is_engine_tool(scope.server, scope.tool) {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            r#"
            SELECT a.call_id AS "call_id!: CallId",
                   a.status,
                   a.requested_by AS "requested_by: UserId",
                   a.context_id AS "context_id!: ContextId",
                   a.mcp_server AS "mcp_server!: McpServerId",
                   a.mcp_tool AS "mcp_tool!: McpToolName",
                   a.args_digest,
                   a.approver_id AS "approver_id!: UserId",
                   a.decided_at AS "decided_at!",
                   a.allow_admits_until AS "allow_admits_until!",
                   a.decision_seal AS "decision_seal!"
            FROM approval_requests a
            JOIN session_records r ON r.context_id = a.context_id
            WHERE a.context_id = $1 AND r.user_id = $2 AND a.requested_by = $2
              AND r.state NOT IN ('completed', 'cancelled', 'failed')
              AND a.status = 'allowed_for_session'
              AND a.mcp_server = $3 AND a.mcp_tool = $4
              AND a.decision_marker = 'approval_decider'
              AND a.approver_id = a.requested_by
              AND a.decided_at IS NOT NULL
              AND a.allow_admits_until IS NOT NULL
              AND a.decision_seal IS NOT NULL
            ORDER BY a.decided_at DESC, a.call_id
            "#,
            scope.context_id as _,
            scope.owner as _,
            scope.server as _,
            scope.tool as _,
        )
        .fetch_all(&*self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                let status =
                    ApprovalStatus::parse(&r.status).ok_or_else(|| SessionsError::Corrupt {
                        column: "approval_requests.status",
                        value: r.status.clone(),
                    })?;
                Ok(StandingAllow {
                    call_id: r.call_id,
                    status,
                    requested_by: r.requested_by,
                    context_id: r.context_id,
                    server: r.mcp_server,
                    tool: r.mcp_tool,
                    args_digest: r.args_digest,
                    approver_id: r.approver_id,
                    decided_at: r.decided_at,
                    admits_until: r.allow_admits_until,
                    seal: r.decision_seal,
                })
            })
            .collect()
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
