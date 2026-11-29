//! `approval_requests` reads and writes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod model;

use chrono::{DateTime, Duration, Utc};
use sqlx::{PgConnection, PgPool};
use systemprompt_identifiers::{
    CallId, ContextId, McpServerId, McpToolName, SessionId, TraceId, UserId,
};
use systemprompt_models::errors::RepositoryError;

pub use model::{
    ApprovalRequest, ApprovalStatus, ApprovalVerdict, ExpiredApproval, NewApprovalRequest,
    args_digest,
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
