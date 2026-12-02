//! `approval_requests` reads and writes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod decide;
mod model;

use chrono::{Duration, Utc};
use sqlx::{PgConnection, PgPool};
use systemprompt_identifiers::{
    CallId, ContextId, McpServerId, McpToolName, SessionId, TraceId, UserId,
};
use systemprompt_models::errors::RepositoryError;

pub use model::{
    ApprovalListFilter, ApprovalRequest, ApprovalStats, ApprovalStatus, ApprovalVerdict,
    ExpiredApproval, NewApprovalRequest, args_digest,
};

#[derive(Debug, Clone)]
pub struct ApprovalRepository {
    pool: PgPool,
}

impl ApprovalRepository {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn open(
        &self,
        req: &NewApprovalRequest<'_>,
    ) -> Result<ApprovalRequest, RepositoryError> {
        let digest = args_digest(req.arguments);
        let expires_at = Utc::now()
            + Duration::try_seconds(i64::try_from(req.expires_in_seconds).unwrap_or(i64::MAX))
                .unwrap_or_else(|| Duration::seconds(900));

        sqlx::query!(
            "INSERT INTO approval_requests (
                 call_id, tool_name, server_name, arguments, args_digest,
                 requested_by, session_id, trace_id, rule, expires_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             ON CONFLICT (call_id) DO NOTHING",
            req.call_id as _,
            req.tool_name as _,
            req.server_name as _,
            req.arguments,
            digest,
            req.requested_by as _,
            req.session_id as _,
            req.trace_id as _,
            req.rule,
            expires_at,
        )
        .execute(&self.pool)
        .await?;

        self.find(req.call_id)
            .await?
            .ok_or_else(|| RepositoryError::not_found("approval request", req.call_id))
    }

    pub async fn open_unique(
        &self,
        req: &NewApprovalRequest<'_>,
    ) -> Result<ApprovalRequest, RepositoryError> {
        let digest = args_digest(req.arguments);
        let expires_at = Utc::now()
            + Duration::try_seconds(i64::try_from(req.expires_in_seconds).unwrap_or(i64::MAX))
                .unwrap_or_else(|| Duration::seconds(900));
        let opened = sqlx::query_scalar!(
            "INSERT INTO approval_requests (
                 call_id, tool_name, server_name, arguments, args_digest,
                 requested_by, session_id, trace_id, rule, expires_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             ON CONFLICT (call_id) DO NOTHING
             RETURNING call_id",
            req.call_id as _,
            req.tool_name as _,
            req.server_name as _,
            req.arguments,
            digest,
            req.requested_by as _,
            req.session_id as _,
            req.trace_id as _,
            req.rule,
            expires_at,
        )
        .fetch_optional(&self.pool)
        .await?;
        if opened.is_none() {
            return Err(RepositoryError::conflict(
                "approval request",
                req.call_id,
                "the call id is already held",
            ));
        }
        self.find(req.call_id)
            .await?
            .ok_or_else(|| RepositoryError::not_found("approval request", req.call_id))
    }

    pub async fn update_context_in(
        conn: &mut PgConnection,
        call_id: &CallId,
        context_id: &ContextId,
        requester: &UserId,
    ) -> Result<bool, RepositoryError> {
        let linked = sqlx::query_scalar!(
            "UPDATE approval_requests SET context_id = $2
             WHERE call_id = $1 AND context_id IS NULL AND requested_by = $3
             RETURNING call_id",
            call_id as _,
            context_id as _,
            requester as _,
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(linked.is_some())
    }

    pub async fn find_context_in(
        conn: &mut PgConnection,
        call_id: &CallId,
    ) -> Result<Option<ContextId>, RepositoryError> {
        let held = sqlx::query_scalar!(
            r#"SELECT context_id AS "context_id!: ContextId" FROM approval_requests
             WHERE call_id = $1 AND context_id IS NOT NULL"#,
            call_id as _,
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(held)
    }

    pub async fn find(&self, call_id: &CallId) -> Result<Option<ApprovalRequest>, RepositoryError> {
        let row = sqlx::query!(
            "SELECT call_id, tool_name, server_name, arguments, args_digest, requested_by,
                    session_id, trace_id, rule, status, approver_id, approver_username,
                    decided_at, decision_note, expires_at, created_at
             FROM approval_requests WHERE call_id = $1",
            call_id as _
        )
        .fetch_optional(&self.pool)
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

    pub async fn list_pending(&self, limit: i64) -> Result<Vec<ApprovalRequest>, RepositoryError> {
        let rows = sqlx::query!(
            "SELECT call_id, tool_name, server_name, arguments, args_digest, requested_by,
                    session_id, trace_id, rule, status, approver_id, approver_username,
                    decided_at, decision_note, expires_at, created_at
             FROM approval_requests
             WHERE status = 'pending' AND expires_at > NOW()
             ORDER BY created_at DESC
             LIMIT $1",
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
            })
            .collect())
    }

    pub async fn list_decided(&self, limit: i64) -> Result<Vec<ApprovalRequest>, RepositoryError> {
        let rows = sqlx::query!(
            "SELECT call_id, tool_name, server_name, arguments, args_digest, requested_by,
                    session_id, trace_id, rule, status, approver_id, approver_username,
                    decided_at, decision_note, expires_at, created_at
             FROM approval_requests
             WHERE status <> 'pending'
             ORDER BY decided_at DESC
             LIMIT $1",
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
            "SELECT call_id, tool_name, server_name, arguments, args_digest, requested_by,
                    session_id, trace_id, rule, status, approver_id, approver_username,
                    decided_at, decision_note, expires_at, created_at
             FROM approval_requests
             WHERE ($1::text IS NULL
                    OR ($1 = 'pending' AND status = 'pending' AND expires_at > NOW())
                    OR ($1 = 'expired' AND (status = 'expired'
                        OR (status = 'pending' AND expires_at <= NOW())))
                    OR ($1 NOT IN ('pending', 'expired') AND status = $1))
             ORDER BY (status = 'pending' AND expires_at > NOW()) DESC, created_at DESC
             LIMIT $2 OFFSET $3",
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

fn parse_status(raw: &str) -> ApprovalStatus {
    match raw {
        "approved" => ApprovalStatus::Approved,
        "allowed_for_session" => ApprovalStatus::AllowedForSession,
        "denied" => ApprovalStatus::Denied,
        "expired" => ApprovalStatus::Expired,
        "pending" => ApprovalStatus::Pending,
        other => {
            tracing::error!(
                status = other,
                "approval_requests.status holds a value outside its CHECK constraint; \
                 treating the call as still pending"
            );
            ApprovalStatus::Pending
        },
    }
}
