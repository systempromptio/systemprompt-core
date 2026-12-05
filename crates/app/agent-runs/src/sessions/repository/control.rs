//! The `session_control_queue` table: commands for one device, numbered per
//! device.
//!
//! The queue's foreign key is `(context_id, device_id)` on
//! `session_records`, so a command can only be addressed to the device the
//! session record names. Numbering takes a transaction-scoped advisory lock
//! on the device, so concurrent writers get gapless, unique numbers.
//!
//! A read by the device stamps each command it returns `delivered_at`. A
//! steer queued again under its message id is `AlreadyQueued` unless its row
//! expired with no read ever returning it: that row moves to the next number
//! on the session's device with a new expiry, so the device reads it once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use systemprompt_identifiers::{ContextId, DeviceId, UserId};

use super::SessionRepository;
use crate::sessions::error::SessionsResult;

/// A queued command's position and when it was queued.
#[derive(Debug, Clone, Copy)]
pub struct QueuedControl {
    pub seq: i64,
    pub created_at: DateTime<Utc>,
}

/// A queued command as the device reads it.
#[derive(Debug, Clone)]
pub struct StoredControl {
    pub seq: i64,
    pub context_id: ContextId,
    // JSON: the `DeviceControl` as queued.
    pub command: serde_json::Value,
    pub sent_by: Option<UserId>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// One command to queue for a device.
#[derive(Debug, Clone, Copy)]
pub struct NewControl<'a> {
    pub device_id: &'a DeviceId,
    pub context_id: &'a ContextId,
    pub kind: &'a str,
    // JSON: the `DeviceControl` as the device reads it.
    pub command: &'a serde_json::Value,
    pub sent_by: Option<&'a UserId>,
    pub expires_at: DateTime<Utc>,
}

impl SessionRepository {
    pub async fn insert_control(
        conn: &mut PgConnection,
        control: NewControl<'_>,
    ) -> SessionsResult<Option<QueuedControl>> {
        sqlx::query_scalar!(
            r#"SELECT 1 AS "locked!" FROM pg_advisory_xact_lock(hashtextextended($1, 0))"#,
            control.device_id as _,
        )
        .fetch_one(&mut *conn)
        .await?;
        let row = sqlx::query!(
            r#"
            INSERT INTO session_control_queue
                (device_id, seq, context_id, command_kind, command, sent_by, expires_at)
            SELECT $1, COALESCE(MAX(seq) + 1, 0), $2, $3, $4, $5, $6
            FROM session_control_queue WHERE device_id = $1
            ON CONFLICT (context_id, (command ->> 'message_id')) WHERE command_kind = 'steer'
            DO UPDATE SET device_id = EXCLUDED.device_id, seq = EXCLUDED.seq,
                sent_by = EXCLUDED.sent_by, created_at = NOW(),
                expires_at = EXCLUDED.expires_at, acknowledged_at = NULL
            WHERE session_control_queue.delivered_at IS NULL
              AND session_control_queue.expires_at <= NOW()
            RETURNING seq, created_at
            "#,
            control.device_id as _,
            control.context_id as _,
            control.kind,
            control.command,
            control.sent_by as _,
            control.expires_at,
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|row| QueuedControl {
            seq: row.seq,
            created_at: row.created_at,
        }))
    }

    pub async fn update_controls_delivered(
        &self,
        device_id: &DeviceId,
        user_id: &UserId,
        after_seq: i64,
        limit: i64,
    ) -> SessionsResult<Vec<StoredControl>> {
        let mut rows = sqlx::query!(
            r#"
            WITH due AS (
                SELECT q.device_id, q.seq
                FROM session_control_queue q
                JOIN session_records r ON r.context_id = q.context_id AND r.device_id = q.device_id
                WHERE q.device_id = $1 AND r.user_id = $2 AND q.seq > $3 AND q.expires_at > NOW()
                ORDER BY q.seq
                LIMIT $4
                FOR UPDATE OF q
            )
            UPDATE session_control_queue q SET delivered_at = COALESCE(q.delivered_at, NOW())
            FROM due
            WHERE q.device_id = due.device_id AND q.seq = due.seq
            RETURNING q.seq, q.context_id AS "context_id: ContextId", q.command,
                      q.sent_by AS "sent_by: UserId", q.created_at, q.expires_at
            "#,
            device_id as _,
            user_id as _,
            after_seq,
            limit,
        )
        .fetch_all(self.pool())
        .await?;
        rows.sort_by_key(|row| row.seq);
        Ok(rows
            .into_iter()
            .map(|r| StoredControl {
                seq: r.seq,
                context_id: r.context_id,
                command: r.command,
                sent_by: r.sent_by,
                created_at: r.created_at,
                expires_at: r.expires_at,
            })
            .collect())
    }

    pub async fn update_controls_acknowledged(
        &self,
        device_id: &DeviceId,
        user_id: &UserId,
        through_seq: i64,
    ) -> SessionsResult<u64> {
        let done = sqlx::query!(
            r#"
            UPDATE session_control_queue q SET acknowledged_at = NOW()
            FROM session_records r
            WHERE r.context_id = q.context_id AND r.device_id = q.device_id
              AND q.device_id = $1 AND r.user_id = $2 AND q.seq <= $3
              AND q.acknowledged_at IS NULL
            "#,
            device_id as _,
            user_id as _,
            through_seq,
        )
        .execute(self.pool())
        .await?;
        Ok(done.rows_affected())
    }
}
