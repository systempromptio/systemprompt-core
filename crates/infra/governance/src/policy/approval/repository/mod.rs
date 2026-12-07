//! `approval_requests` reads and writes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod decide;
mod listing;
mod model;

use chrono::{Duration, Utc};
use sqlx::{PgConnection, PgPool};
use systemprompt_identifiers::{
    CallId, ContextId, McpServerId, McpToolName, SessionId, TraceId, UserId,
};
use systemprompt_models::errors::RepositoryError;

pub use model::{
    ApprovalListFilter, ApprovalRequest, ApprovalStats, ApprovalStatus, ApprovalVerdict,
    DECISION_MARKER, DecisionRecord, ExpiredApproval, HeldSpend, NewApprovalRequest, OpenHold,
    SealedAllow, VerifiedAllow, args_digest,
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
                 requested_by, session_id, trace_id, rule, expires_at,
                 mcp_server, mcp_tool
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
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
            req.target.map(|target| &target.server) as _,
            req.target.map(|target| &target.tool) as _,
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
        let mut conn = self.pool.acquire().await?;
        Self::open_unique_in(&mut conn, req).await
    }

    pub async fn open_unique_in(
        conn: &mut PgConnection,
        req: &NewApprovalRequest<'_>,
    ) -> Result<ApprovalRequest, RepositoryError> {
        let digest = args_digest(req.arguments);
        let expires_at = Utc::now()
            + Duration::try_seconds(i64::try_from(req.expires_in_seconds).unwrap_or(i64::MAX))
                .unwrap_or_else(|| Duration::seconds(900));
        let opened = sqlx::query_scalar!(
            "INSERT INTO approval_requests (
                 call_id, tool_name, server_name, arguments, args_digest,
                 requested_by, session_id, trace_id, rule, expires_at,
                 mcp_server, mcp_tool
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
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
            req.target.map(|target| &target.server) as _,
            req.target.map(|target| &target.tool) as _,
        )
        .fetch_optional(&mut *conn)
        .await?;
        if opened.is_none() {
            return Err(RepositoryError::conflict(
                "approval request",
                req.call_id,
                "the call id is already held",
            ));
        }
        Self::find_in(conn, req.call_id)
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
               AND status = 'pending'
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
        let mut conn = self.pool.acquire().await?;
        Self::find_in(&mut conn, call_id).await
    }

    pub async fn find_in(
        conn: &mut PgConnection,
        call_id: &CallId,
    ) -> Result<Option<ApprovalRequest>, RepositoryError> {
        let row = sqlx::query!(
            r#"SELECT call_id, tool_name, server_name, arguments, args_digest, requested_by,
                    session_id, trace_id, rule, status, approver_id, approver_username,
                    decided_at, decision_note, expires_at, created_at,
                    context_id AS "context_id: ContextId"
             FROM approval_requests WHERE call_id = $1"#,
            call_id as _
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
            context_id: r.context_id,
        }))
    }
}

fn parse_status(raw: &str) -> ApprovalStatus {
    ApprovalStatus::parse(raw).unwrap_or_else(|| {
        tracing::error!(
            status = raw,
            "approval_requests.status holds a value outside its CHECK constraint; \
             treating the call as still pending"
        );
        ApprovalStatus::Pending
    })
}
