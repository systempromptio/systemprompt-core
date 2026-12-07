//! The listings and counts of `approval_requests`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{
    CallId, ContextId, McpServerId, McpToolName, SessionId, TraceId, UserId,
};
use systemprompt_models::errors::RepositoryError;

use super::{ApprovalListFilter, ApprovalRepository, ApprovalRequest, ApprovalStats, parse_status};

impl ApprovalRepository {
    pub async fn list_pending(&self, limit: i64) -> Result<Vec<ApprovalRequest>, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT call_id, tool_name, server_name, arguments, args_digest, requested_by,
                    session_id, trace_id, rule, status, approver_id, approver_username,
                    decided_at, decision_note, expires_at, created_at,
                    context_id AS "context_id: ContextId"
             FROM approval_requests
             WHERE status = 'pending' AND expires_at > NOW()
             ORDER BY created_at DESC
             LIMIT $1"#,
            limit
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| ApprovalRequest {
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
                context_id: r.context_id,
            })
            .collect())
    }

    pub async fn list_decided(&self, limit: i64) -> Result<Vec<ApprovalRequest>, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT call_id, tool_name, server_name, arguments, args_digest, requested_by,
                    session_id, trace_id, rule, status, approver_id, approver_username,
                    decided_at, decision_note, expires_at, created_at,
                    context_id AS "context_id: ContextId"
             FROM approval_requests
             WHERE status <> 'pending'
             ORDER BY decided_at DESC
             LIMIT $1"#,
            limit
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| ApprovalRequest {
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
                context_id: r.context_id,
            })
            .collect())
    }

    pub async fn list(
        &self,
        filter: ApprovalListFilter,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<ApprovalRequest>, i64), RepositoryError> {
        let status = filter.as_param();
        let rows = sqlx::query!(
            r#"SELECT call_id, tool_name, server_name, arguments, args_digest, requested_by,
                    session_id, trace_id, rule, status, approver_id, approver_username,
                    decided_at, decision_note, expires_at, created_at,
                    context_id AS "context_id: ContextId"
             FROM approval_requests
             WHERE ($1::text IS NULL
                    OR ($1 = 'pending' AND status = 'pending' AND expires_at > NOW())
                    OR ($1 = 'expired' AND (status = 'expired'
                        OR (status = 'pending' AND expires_at <= NOW())))
                    OR ($1 NOT IN ('pending', 'expired') AND status = $1))
             ORDER BY (status = 'pending' AND expires_at > NOW()) DESC, created_at DESC
             LIMIT $2 OFFSET $3"#,
            status,
            limit,
            offset
        )
        .fetch_all(&self.pool)
        .await?;
        let total = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "total!" FROM approval_requests
             WHERE ($1::text IS NULL
                    OR ($1 = 'pending' AND status = 'pending' AND expires_at > NOW())
                    OR ($1 = 'expired' AND (status = 'expired'
                        OR (status = 'pending' AND expires_at <= NOW())))
                    OR ($1 NOT IN ('pending', 'expired') AND status = $1))"#,
            status
        )
        .fetch_one(&self.pool)
        .await?;
        let requests = rows
            .into_iter()
            .map(|r| ApprovalRequest {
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
                context_id: r.context_id,
            })
            .collect();
        Ok((requests, total))
    }

    pub async fn stats(&self) -> Result<ApprovalStats, RepositoryError> {
        let stats = sqlx::query_as!(
            ApprovalStats,
            r#"SELECT
                 COUNT(*) FILTER (WHERE status = 'pending' AND expires_at > NOW()) AS "pending!",
                 COUNT(*) FILTER (WHERE status IN ('approved', 'allowed_for_session')) AS "approved!",
                 COUNT(*) FILTER (WHERE status = 'denied') AS "denied!",
                 COUNT(*) FILTER (WHERE status = 'expired'
                                  OR (status = 'pending' AND expires_at <= NOW())) AS "expired!",
                 MIN(created_at) FILTER (WHERE status = 'pending' AND expires_at > NOW())
                     AS oldest_pending_at
               FROM approval_requests"#
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(stats)
    }
}
