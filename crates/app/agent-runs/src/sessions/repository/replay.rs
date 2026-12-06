//! The newest custom events of one name at or before a position, newest
//! first: what a reader opening a session fresh is replayed after its
//! snapshot.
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
}
