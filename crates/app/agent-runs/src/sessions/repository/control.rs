//! The `session_control_queue` table: commands for one device, numbered per
//! device.
//!
//! The queue's foreign key is `(context_id, device_id)` on
//! `session_records`, so a command can only be addressed to the device the
//! session record names. Numbering takes a transaction-scoped advisory lock
//! on the device, so concurrent writers get gapless, unique numbers.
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
    ) -> SessionsResult<QueuedControl> {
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
            RETURNING seq, created_at
            "#,
            control.device_id as _,
            control.context_id as _,
            control.kind,
            control.command,
            control.sent_by as _,
            control.expires_at,
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(QueuedControl {
            seq: row.seq,
            created_at: row.created_at,
        })
    }
}
