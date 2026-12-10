//! Reading the log at or before a position for a reader opening a session
//! fresh: the newest custom events of one name, newest first, replayed after
//! its snapshot; the custom events of one name from the latest one whose
//! value is flagged `baseline`, in log order (from the start when none is);
//! and the events that mark the snapshot's messages, in log order.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ContextId;

use super::SessionRepository;
use super::events::StoredEvent;
use crate::sessions::error::SessionsResult;

impl SessionRepository {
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
    ) -> SessionsResult<Vec<serde_json::Value>> {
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
