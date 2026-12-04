//! [`ApprovalLinkRepository`]: which session a held call belongs to, the
//! owner's pending held calls, and the single spend of a held allow by the
//! remote role's `tools/call`.
//!
//! A held allow is spent with one `UPDATE ... WHERE consumed_at IS NULL ...
//! RETURNING` that also names the session, its owner, the tool and the
//! argument digest, so two concurrent sends cannot both spend it.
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
use systemprompt_identifiers::{CallId, ContextId, McpToolName, UserId};

use crate::sessions::SessionsResult;

/// A held call as a role's `tools/call` is checked against it: the session
/// that holds it and that session's owner, the tool and argument digest it
/// was held for, its decision (`approval_requests.status`) and whether a
/// call spent it.
#[derive(Debug, Clone)]
pub struct HeldCallRow {
    pub context_id: Option<ContextId>,
    pub requested_by: UserId,
    pub owner: Option<UserId>,
    pub tool_name: McpToolName,
    pub args_digest: String,
    pub status: String,
    pub consumed: bool,
}

/// The one call that may spend a held allow.
#[derive(Debug, Clone, Copy)]
pub struct HeldCallSpend<'a> {
    pub call_id: &'a CallId,
    pub context_id: &'a ContextId,
    pub owner: &'a UserId,
    pub tool_name: &'a McpToolName,
    pub args_digest: &'a str,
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
                   a.tool_name AS "tool_name: McpToolName", a.args_digest,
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
            tool_name: r.tool_name,
            args_digest: r.args_digest,
            status: r.status,
            consumed: r.consumed,
        }))
    }

    pub async fn update_spent(&self, spend: &HeldCallSpend<'_>) -> SessionsResult<bool> {
        let spent = sqlx::query_scalar!(
            r#"
            UPDATE approval_requests a SET consumed_at = NOW()
            FROM session_records r
            WHERE a.call_id = $1 AND a.context_id = $2 AND r.context_id = a.context_id
              AND r.user_id = $3 AND a.requested_by = $3
              AND a.tool_name = $4 AND a.args_digest = $5
              AND a.status IN ('approved', 'allowed_for_session')
              AND a.consumed_at IS NULL
            RETURNING a.call_id AS "call_id!: CallId"
            "#,
            spend.call_id as _,
            spend.context_id as _,
            spend.owner as _,
            spend.tool_name as _,
            spend.args_digest,
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(spent.is_some())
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
