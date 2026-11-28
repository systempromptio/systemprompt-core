//! [`ApprovalLinkRepository`]: which session a held call belongs to, the
//! owner's pending held calls, and the timeout of held calls past their
//! time.
//!
//! A held call belongs to the session whose log carries its
//! `approval_requested` event (`value.approval.call_id`). The timeout uses
//! the store's own first-decision-wins guard (`status = 'pending'`), so a
//! decision and a timeout racing on one row cannot both apply.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{CallId, ContextId, UserId};

use crate::sessions::SessionsResult;

/// A held call the timeout marked `expired`.
#[derive(Debug, Clone)]
pub struct ExpiredApproval {
    pub call_id: CallId,
    pub decided_at: DateTime<Utc>,
}

/// A pending held call of one of the owner's sessions.
#[derive(Debug, Clone)]
pub struct PendingLink {
    pub call_id: CallId,
    pub context_id: ContextId,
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
            SELECT context_id AS "context_id: ContextId" FROM session_events
            WHERE custom_name = 'approval_requested'
              AND event #>> '{value,approval,call_id}' = $1
            ORDER BY seq
            LIMIT 1
            "#,
            call_id as _,
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(context)
    }

    /// The owner's pending, unexpired held calls, oldest first.
    pub async fn list_pending_for(&self, owner: &UserId) -> SessionsResult<Vec<PendingLink>> {
        let rows = sqlx::query!(
            r#"
            SELECT held.call_id AS "call_id!: CallId", held.context_id AS "context_id!: ContextId"
            FROM (
                SELECT DISTINCT ON (a.call_id) a.call_id, e.context_id, a.created_at
                FROM approval_requests a
                JOIN session_events e
                  ON e.custom_name = 'approval_requested'
                 AND e.event #>> '{value,approval,call_id}' = a.call_id
                JOIN session_records r ON r.context_id = e.context_id
                WHERE r.user_id = $1 AND a.status = 'pending' AND a.expires_at > NOW()
                ORDER BY a.call_id, e.seq
            ) AS held
            ORDER BY held.created_at, held.call_id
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

    /// Marks up to `limit` held calls past their time `expired`.
    pub async fn update_expired_due(&self, limit: i64) -> SessionsResult<Vec<ExpiredApproval>> {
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
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| ExpiredApproval {
                call_id: r.call_id,
                decided_at: r.decided_at,
            })
            .collect())
    }

    /// Marks one held call `expired` when it is pending and past its time.
    pub async fn update_expired_one(
        &self,
        call_id: &CallId,
    ) -> SessionsResult<Option<DateTime<Utc>>> {
        let decided = sqlx::query_scalar!(
            r#"
            UPDATE approval_requests
            SET status = 'expired', decided_at = NOW()
            WHERE call_id = $1 AND status = 'pending' AND expires_at <= NOW()
            RETURNING decided_at AS "decided_at!"
            "#,
            call_id as _,
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(decided)
    }
}
