//! Reading the log at or before a position for a reader opening a session
//! fresh: the newest custom events of one name, newest first, replayed after
//! its snapshot; the custom events of one name from the latest one whose
//! value is flagged `baseline`, in log order (from the start when none is);
//! the events that mark the snapshot's messages, in log order; and, for a
//! device's index of its own sessions, the latest project and session row
//! change of each row id since each record's latest baseline.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::Value;
use systemprompt_identifiers::{ContextId, DeviceId, UserId};

use super::SessionRepository;
use super::events::StoredEvent;
use crate::sessions::error::SessionsResult;

/// The latest row change of one project or session row id of a device's
/// record, at its position in that record's log.
#[derive(Debug, Clone)]
pub struct IndexedChange {
    pub context_id: ContextId,
    pub seq: i64,
    // JSON: the stored AG-UI custom event carrying the change.
    pub event: Value,
}

/// How much of a device's records its index reads: the most recently
/// updated `records`, and at most `rows` row changes across them.
#[derive(Debug, Clone, Copy)]
pub struct IndexBound {
    pub records: i64,
    pub rows: i64,
}

impl SessionRepository {
    pub async fn list_device_index_changes(
        &self,
        (owner, device_id): (&UserId, &DeviceId),
        name: &str,
        bound: IndexBound,
    ) -> SessionsResult<Vec<IndexedChange>> {
        let rows = sqlx::query!(
            r#"
            SELECT DISTINCT ON (e.context_id, e.event -> 'value' -> 'change' -> 'row' ->> 'id')
                   e.context_id AS "context_id: ContextId", e.seq, e.event
            FROM session_events e
            WHERE e.context_id IN (
                    SELECT r.context_id FROM session_records r
                    WHERE r.provenance = 'device' AND r.user_id = $1 AND r.device_id = $2
                    ORDER BY r.updated_at DESC
                    LIMIT $4
                  )
              AND e.custom_name = $3
              AND e.event -> 'value' -> 'change' ->> 'change' IN (
                  'project_updated', 'project_deleted',
                  'session_created', 'session_updated', 'session_deleted'
              )
              AND e.seq >= COALESCE((
                  SELECT MAX(b.seq) FROM session_events b
                  WHERE b.context_id = e.context_id AND b.custom_name = $3
                    AND b.event -> 'value' -> 'baseline' = 'true'::jsonb
              ), 0)
            ORDER BY e.context_id, e.event -> 'value' -> 'change' -> 'row' ->> 'id', e.seq DESC
            LIMIT $5
            "#,
            owner as _,
            device_id as _,
            name,
            bound.records,
            bound.rows,
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| IndexedChange {
                context_id: r.context_id,
                seq: r.seq,
                event: r.event,
            })
            .collect())
    }

    pub async fn list_custom_events_through(
        &self,
        context_id: &ContextId,
        name: &str,
        through_seq: i64,
        limit: i64,
    ) -> SessionsResult<Vec<StoredEvent>> {
        let rows = sqlx::query!(
            r#"
            SELECT seq, turn, event FROM session_events
            WHERE context_id = $1 AND custom_name = $2 AND seq <= $3
            ORDER BY seq DESC
            LIMIT $4
            "#,
            context_id as _,
            name,
            through_seq,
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

    pub async fn list_custom_events_from_baseline(
        &self,
        context_id: &ContextId,
        name: &str,
        limit: i64,
    ) -> SessionsResult<Vec<StoredEvent>> {
        let rows = sqlx::query!(
            r#"
            SELECT seq, turn, event FROM session_events
            WHERE context_id = $1 AND custom_name = $2
              AND seq >= COALESCE((
                  SELECT MAX(b.seq) FROM session_events b
                  WHERE b.context_id = $1 AND b.custom_name = $2
                    AND b.event -> 'value' -> 'baseline' = 'true'::jsonb
              ), 0)
            ORDER BY seq
            LIMIT $3
            "#,
            context_id as _,
            name,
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

    // JSON: stored AG-UI events, as the log holds them.
    pub async fn list_marking_events_through(
        &self,
        context_id: &ContextId,
        types: &[String],
        custom_names: &[String],
        through_seq: i64,
    ) -> SessionsResult<Vec<Value>> {
        let events = sqlx::query_scalar!(
            r#"
            SELECT event FROM session_events
            WHERE context_id = $1 AND seq <= $4
              AND (event_type = ANY($2::text[]) OR custom_name = ANY($3::text[]))
            ORDER BY seq
            "#,
            context_id as _,
            types,
            custom_names,
            through_seq,
        )
        .fetch_all(self.pool())
        .await?;
        Ok(events)
    }
}
