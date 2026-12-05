//! The `session_transcript` table: the parts of a session in `(turn, position)`
//! order, each with its raw `part` and its redacted `client_part`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::{AiToolCallId, ContextId, MessageId, UserId};

use super::SessionRepository;
use crate::sessions::error::SessionsResult;

/// One part to append at the end of its turn.
#[derive(Debug, Clone, Copy)]
pub struct NewPart<'a> {
    pub turn: i32,
    pub message_id: &'a MessageId,
    pub role: &'a str,
    pub kind: &'a str,
    pub call_id: Option<&'a AiToolCallId>,
    // JSON: the AG-UI message, tool-call arguments verbatim.
    pub part: &'a serde_json::Value,
    // JSON: the same message through the audit redaction.
    pub client_part: &'a serde_json::Value,
}

impl SessionRepository {
    pub async fn insert_part(
        conn: &mut PgConnection,
        context_id: &ContextId,
        part: NewPart<'_>,
    ) -> SessionsResult<bool> {
        let inserted = sqlx::query_scalar!(
            r#"
            INSERT INTO session_transcript
                (context_id, turn, position, message_id, role, part_kind, call_id, part, client_part)
            SELECT $1, $2, COALESCE(MAX(position) + 1, 0), $3, $4, $5, $6, $7, $8
            FROM session_transcript WHERE context_id = $1 AND turn = $2
            ON CONFLICT (context_id, message_id) WHERE role = 'user' DO NOTHING
            RETURNING message_id
            "#,
            context_id as _,
            part.turn,
            part.message_id as _,
            part.role,
            part.kind,
            part.call_id as _,
            part.part,
            part.client_part,
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(inserted.is_some())
    }

    pub async fn list_waiting_messages(
        conn: &mut PgConnection,
        context_id: &ContextId,
    ) -> SessionsResult<Vec<(MessageId, i32)>> {
        let waiting = sqlx::query!(
            r#"
            SELECT t.message_id, t.turn
            FROM session_transcript t
            WHERE t.context_id = $1 AND t.role = 'user'
              AND NOT EXISTS (
                  SELECT 1 FROM session_events e
                  WHERE e.context_id = t.context_id AND e.event_type = 'RUN_FINISHED'
                    AND e.turn >= t.turn
                    AND NOT COALESCE(e.event #> '{result,steers_untaken}', '[]'::jsonb)
                        @> jsonb_build_array(t.message_id)
              )
            ORDER BY t.turn, t.position
            "#,
            context_id as _,
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(waiting
            .into_iter()
            .map(|row| (MessageId::new(row.message_id), row.turn))
            .collect())
    }

    pub async fn find_started_by_key(
        conn: &mut PgConnection,
        owner: &UserId,
        message_id: &MessageId,
    ) -> SessionsResult<Option<ContextId>> {
        let started = sqlx::query_scalar!(
            r#"
            SELECT t.context_id AS "context_id!: ContextId" FROM session_transcript t
            JOIN session_records r ON r.context_id = t.context_id
            WHERE r.user_id = $1 AND t.role = 'user' AND t.message_id = $2
            LIMIT 1
            "#,
            owner as _,
            message_id as _,
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(started)
    }

    pub async fn list_user_message_ids(
        conn: &mut PgConnection,
        context_id: &ContextId,
        message_ids: &[String],
    ) -> SessionsResult<Vec<MessageId>> {
        let held = sqlx::query_scalar!(
            r#"
            SELECT message_id FROM session_transcript
            WHERE context_id = $1 AND role = 'user' AND message_id = ANY($2::text[])
            "#,
            context_id as _,
            message_ids,
        )
        .fetch_all(&mut *conn)
        .await?;
        Ok(held.into_iter().map(MessageId::new).collect())
    }

    /// The first `limit` client parts, in transcript order.
    // JSON: a client part is a redacted AG-UI message, free-form like the
    // snapshot it is served in.
    pub async fn list_client_parts(
        &self,
        context_id: &ContextId,
        limit: i64,
    ) -> SessionsResult<Vec<serde_json::Value>> {
        let parts = sqlx::query_scalar!(
            r#"
            SELECT client_part FROM session_transcript
            WHERE context_id = $1
            ORDER BY turn, position
            LIMIT $2
            "#,
            context_id as _,
            limit,
        )
        .fetch_all(self.pool())
        .await?;
        Ok(parts)
    }
}
