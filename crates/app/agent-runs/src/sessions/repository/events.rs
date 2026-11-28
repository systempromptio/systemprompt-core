//! `session_events`: the ordered log of one session, keyed `(context_id, seq)`.
//!
//! An append names its positions and is idempotent on the key: an event
//! already recorded at its `seq` is skipped, and only the events this call
//! inserted are returned, so the transcript derives each part once. An event
//! at a taken `seq` that differs from the recorded one is a conflict, found
//! before anything is written. Every append commits with a `pg_notify` on
//! `session_events` carrying the context id.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::ContextId;
use systemprompt_models::agui::AgUiEvent;

use super::SessionRepository;
use crate::sessions::error::{SessionsError, SessionsResult};

/// One logged event as stored: its position, turn and AG-UI JSON.
#[derive(Debug, Clone)]
pub struct StoredEvent {
    pub seq: i64,
    pub turn: i32,
    // JSON: the AG-UI event as appended.
    pub event: serde_json::Value,
}

/// What bounds a session's open snapshot: the last position, and the first
/// text message or tool call that has started and not ended.
#[derive(Debug, Clone, Copy)]
pub struct SnapshotBounds {
    pub max_seq: Option<i64>,
    pub earliest_open: Option<i64>,
}

/// One event to insert, already serialised.
#[derive(Debug, Clone)]
pub struct EventRow {
    pub seq: i64,
    pub turn: i32,
    pub event_type: String,
    pub custom_name: Option<String>,
    // JSON: the AG-UI event as appended.
    pub event: serde_json::Value,
}

impl SessionRepository {
    /// The positions among `rows` already holding a different event.
    pub async fn list_conflicting_seqs(
        conn: &mut PgConnection,
        context_id: &ContextId,
        rows: &[EventRow],
    ) -> SessionsResult<Vec<i64>> {
        let seqs: Vec<i64> = rows.iter().map(|r| r.seq).collect();
        let events: Vec<serde_json::Value> = rows.iter().map(|r| r.event.clone()).collect();
        let conflicts = sqlx::query_scalar!(
            r#"
            SELECT u.seq AS "seq!"
            FROM UNNEST($2::bigint[], $3::jsonb[]) AS u(seq, event)
            JOIN session_events s ON s.context_id = $1 AND s.seq = u.seq
            WHERE s.event <> u.event
            ORDER BY u.seq
            "#,
            context_id as _,
            &seqs,
            &events,
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(conflicts)
    }

    /// Inserts the rows not yet recorded; returns the positions it inserted.
    pub async fn insert_events(
        conn: &mut PgConnection,
        context_id: &ContextId,
        rows: &[EventRow],
    ) -> SessionsResult<Vec<i64>> {
        let seqs: Vec<i64> = rows.iter().map(|r| r.seq).collect();
        let turns: Vec<i32> = rows.iter().map(|r| r.turn).collect();
        let types: Vec<String> = rows.iter().map(|r| r.event_type.clone()).collect();
        let customs: Vec<String> = rows
            .iter()
            .map(|r| r.custom_name.clone().unwrap_or_default())
            .collect();
        let events: Vec<serde_json::Value> = rows.iter().map(|r| r.event.clone()).collect();
        let inserted = sqlx::query_scalar!(
            r#"
            INSERT INTO session_events (context_id, seq, turn, event_type, custom_name, event)
            SELECT $1, u.seq, u.turn, u.event_type, NULLIF(u.custom_name, ''), u.event
            FROM UNNEST($2::bigint[], $3::int4[], $4::text[], $5::text[], $6::jsonb[])
                AS u(seq, turn, event_type, custom_name, event)
            ON CONFLICT (context_id, seq) DO NOTHING
            RETURNING seq
            "#,
            context_id as _,
            &seqs,
            &turns,
            &types,
            &customs,
            &events,
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(inserted)
    }

    pub async fn notify_appended(
        conn: &mut PgConnection,
        context_id: &ContextId,
    ) -> SessionsResult<()> {
        sqlx::query_scalar!(
            r#"SELECT 1 AS "notified!" FROM pg_notify('session_events', $1)"#,
            context_id as _,
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(())
    }

    /// The next free position and the latest turn, under the caller's lock.
    pub async fn find_next_position(
        conn: &mut PgConnection,
        context_id: &ContextId,
    ) -> SessionsResult<(i64, i32)> {
        let row = sqlx::query!(
            r#"
            SELECT COALESCE(MAX(seq) + 1, 0) AS "next!", COALESCE(MAX(turn), 0) AS "turn!"
            FROM session_events WHERE context_id = $1
            "#,
            context_id as _,
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok((row.next, row.turn))
    }

    /// The events of one turn of the given types, in log order.
    pub async fn list_turn_events(
        conn: &mut PgConnection,
        context_id: &ContextId,
        turn: i32,
        types: &[String],
    ) -> SessionsResult<Vec<AgUiEvent>> {
        let rows = sqlx::query_scalar!(
            r#"
            SELECT event FROM session_events
            WHERE context_id = $1 AND turn = $2 AND event_type = ANY($3::text[])
            ORDER BY seq
            "#,
            context_id as _,
            turn,
            types,
        )
        .fetch_all(&mut *conn)
        .await?;
        rows.into_iter()
            .map(|event| serde_json::from_value(event).map_err(SessionsError::from))
            .collect()
    }

    pub async fn list_events_after(
        &self,
        context_id: &ContextId,
        after_seq: i64,
        limit: i64,
    ) -> SessionsResult<Vec<StoredEvent>> {
        let rows = sqlx::query!(
            r#"
            SELECT seq, turn, event FROM session_events
            WHERE context_id = $1 AND seq > $2
            ORDER BY seq
            LIMIT $3
            "#,
            context_id as _,
            after_seq,
            limit,
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| StoredEvent {
                seq: r.seq,
                turn: r.turn,
                event: r.event,
            })
            .collect())
    }

    pub async fn find_snapshot_bounds(
        &self,
        context_id: &ContextId,
    ) -> SessionsResult<SnapshotBounds> {
        let row = sqlx::query!(
            r#"
            SELECT
                (SELECT MAX(seq) FROM session_events WHERE context_id = $1) AS max_seq,
                (SELECT MIN(s.seq) FROM session_events s
                 WHERE s.context_id = $1
                   AND ((s.event_type = 'TEXT_MESSAGE_START' AND NOT EXISTS (
                            SELECT 1 FROM session_events e
                            WHERE e.context_id = $1 AND e.event_type = 'TEXT_MESSAGE_END'
                              AND e.event ->> 'messageId' = s.event ->> 'messageId'))
                     OR (s.event_type = 'TOOL_CALL_START' AND NOT EXISTS (
                            SELECT 1 FROM session_events e
                            WHERE e.context_id = $1 AND e.event_type = 'TOOL_CALL_END'
                              AND e.event ->> 'toolCallId' = s.event ->> 'toolCallId')))
                ) AS earliest_open
            "#,
            context_id as _,
        )
        .fetch_one(self.pool())
        .await?;
        Ok(SnapshotBounds {
            max_seq: row.max_seq,
            earliest_open: row.earliest_open,
        })
    }

    /// The latest state snapshot at or before `through`.
    pub async fn find_state_snapshot(
        &self,
        context_id: &ContextId,
        through: i64,
    ) -> SessionsResult<Option<StoredEvent>> {
        let row = sqlx::query!(
            r#"
            SELECT seq, turn, event FROM session_events
            WHERE context_id = $1 AND event_type = 'STATE_SNAPSHOT' AND seq <= $2
            ORDER BY seq DESC
            LIMIT 1
            "#,
            context_id as _,
            through,
        )
        .fetch_optional(self.pool())
        .await?;
        Ok(row.map(|r| StoredEvent {
            seq: r.seq,
            turn: r.turn,
            event: r.event,
        }))
    }

    /// The first state delta in `(after, through]`.
    pub async fn find_first_state_delta(
        &self,
        context_id: &ContextId,
        after: i64,
        through: i64,
    ) -> SessionsResult<Option<i64>> {
        let seq = sqlx::query_scalar!(
            r#"
            SELECT MIN(seq) FROM session_events
            WHERE context_id = $1 AND event_type = 'STATE_DELTA' AND seq > $2 AND seq <= $3
            "#,
            context_id as _,
            after,
            through,
        )
        .fetch_one(self.pool())
        .await?;
        Ok(seq)
    }

    /// How many events of the given types sit at or before `through`, and
    /// the turn of the event at `through`.
    pub async fn count_completed_through(
        &self,
        context_id: &ContextId,
        types: &[String],
        through: i64,
    ) -> SessionsResult<(i64, i32)> {
        let row = sqlx::query!(
            r#"
            SELECT
                (SELECT COUNT(*) FROM session_events
                 WHERE context_id = $1 AND event_type = ANY($2::text[]) AND seq <= $3) AS "completed!",
                (SELECT turn FROM session_events WHERE context_id = $1 AND seq = $3) AS turn
            "#,
            context_id as _,
            types,
            through,
        )
        .fetch_one(self.pool())
        .await?;
        Ok((row.completed, row.turn.unwrap_or(0)))
    }
}
