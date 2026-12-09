//! A child session's record: opened when a sub-task of a session the
//! instance runs starts, under the context derived from its parent and its
//! engine session, with the parent's owner, agent, mode, provenance and
//! addressing, so the child's log is read and kept as any record's is. A
//! record opened here is returned with its owner and its agent, which name
//! the context the service registers for it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::{ContextId, UserId};

use super::SessionRepository;
use crate::sessions::error::SessionsResult;

impl SessionRepository {
    pub async fn insert_child_record(
        conn: &mut PgConnection,
        parent: &ContextId,
        child: &ContextId,
    ) -> SessionsResult<Option<(UserId, String)>> {
        let created = sqlx::query!(
            r#"
            INSERT INTO session_records
                (context_id, parent_context_id, user_id, agent_name, mode, provenance, device_id,
                 isolation, workspace, node_id, schedule_id, model, effort)
            SELECT $2, p.context_id, p.user_id, p.agent_name, p.mode, p.provenance, p.device_id,
                   p.isolation, p.workspace, p.node_id, p.schedule_id, p.model, p.effort
            FROM session_records p
            WHERE p.context_id = $1
            ON CONFLICT (context_id) DO NOTHING
            RETURNING user_id AS "user_id: UserId", agent_name
            "#,
            parent as _,
            child as _,
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(created.map(|row| (row.user_id, row.agent_name)))
    }
}
