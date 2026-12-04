//! Settling `approval_requests` rows: a decision on a pending call, the
//! expiry of calls whose deadline passed, and the single spend of an allow.
//!
//! An allow is spent by one `UPDATE ... WHERE consumed_at IS NULL ...
//! RETURNING` that also compares the session, the requester, the managed MCP
//! server, the tool and the argument digest exactly, so two concurrent spends
//! of one allow cannot both succeed. Whether the session belongs to the
//! requester is the session store's to check before it asks for the spend.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use systemprompt_identifiers::{CallId, McpServerId, McpToolName, SessionId, TraceId, UserId};
use systemprompt_models::errors::RepositoryError;

use super::{
    ApprovalRepository, ApprovalRequest, ApprovalVerdict, ExpiredApproval, HeldSpend, parse_status,
};

impl ApprovalRepository {
    pub async fn resolve(
        &self,
        call_id: &CallId,
        verdict: &ApprovalVerdict<'_>,
    ) -> Result<Option<ApprovalRequest>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        Self::resolve_in(&mut conn, call_id, verdict).await
    }

    pub async fn resolve_in(
        conn: &mut PgConnection,
        call_id: &CallId,
        verdict: &ApprovalVerdict<'_>,
    ) -> Result<Option<ApprovalRequest>, RepositoryError> {
        let ApprovalVerdict {
            status,
            approver_id,
            approver_username,
            note,
        } = *verdict;
        debug_assert!(
            status.is_resolved(),
            "resolve() cannot set status back to pending"
        );

        let row = sqlx::query!(
            "UPDATE approval_requests
             SET status = $2, approver_id = $3, approver_username = $4,
                 decision_note = $5, decided_at = NOW()
             WHERE call_id = $1 AND status = 'pending' AND expires_at > NOW()
             RETURNING call_id, tool_name, server_name, arguments, args_digest, requested_by,
                       session_id, trace_id, rule, status, approver_id, approver_username,
                       decided_at, decision_note, expires_at, created_at",
            call_id as _,
            status as _,
            approver_id as _,
            approver_username,
            note,
        )
        .fetch_optional(&mut *conn)
        .await?;

        Ok(row.map(|r| ApprovalRequest {
            call_id: CallId::new(r.call_id),
            tool_name: McpToolName::new(r.tool_name),
            server_name: McpServerId::new(r.server_name),
            arguments: r.arguments,
            args_digest: r.args_digest,
            requested_by: UserId::new(r.requested_by),
            session_id: r.session_id.map(SessionId::new),
            trace_id: r.trace_id.map(TraceId::new),
            rule: r.rule,
            status: parse_status(&r.status),
            approver_id: r.approver_id.map(UserId::new),
            approver_username: r.approver_username,
            decided_at: r.decided_at,
            decision_note: r.decision_note,
            expires_at: r.expires_at,
            created_at: r.created_at,
        }))
    }

    pub async fn update_spent(&self, spend: &HeldSpend<'_>) -> Result<bool, RepositoryError> {
        let consumed = sqlx::query_scalar!(
            r#"
            UPDATE approval_requests SET consumed_at = NOW()
            WHERE call_id = $1 AND context_id = $2 AND requested_by = $3
              AND mcp_server = $4 AND mcp_tool = $5 AND args_digest = $6
              AND status IN ('approved', 'allowed_for_session')
              AND consumed_at IS NULL
            RETURNING call_id AS "call_id!: CallId"
            "#,
            spend.call_id as _,
            spend.context_id as _,
            spend.requested_by as _,
            spend.server as _,
            spend.tool as _,
            spend.args_digest,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(consumed.is_some())
    }

    pub async fn expire_due(&self, limit: i64) -> Result<Vec<ExpiredApproval>, RepositoryError> {
        let rows = sqlx::query!(
            r#"
            UPDATE approval_requests
            SET status = 'expired', decided_at = NOW()
            WHERE call_id IN (
                SELECT call_id FROM approval_requests
                WHERE status = 'pending' AND expires_at <= NOW()
                ORDER BY expires_at
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            )
              AND status = 'pending'
            RETURNING call_id AS "call_id: CallId", decided_at AS "decided_at!"
            "#,
            limit,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| ExpiredApproval {
                call_id: r.call_id,
                decided_at: r.decided_at,
            })
            .collect())
    }

    pub async fn expire_one(
        &self,
        call_id: &CallId,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError> {
        let decided = sqlx::query_scalar!(
            r#"
            UPDATE approval_requests
            SET status = 'expired', decided_at = NOW()
            WHERE call_id = $1 AND status = 'pending' AND expires_at <= NOW()
            RETURNING decided_at AS "decided_at!"
            "#,
            call_id as _,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(decided)
    }
}
