//! `session_tool_grants`: "always allow this tool for this session".
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::{ContextId, UserId};

use super::SessionRepository;
use crate::sessions::error::SessionsResult;

impl SessionRepository {
    /// Writes the grant; the first grant of a tool in a session wins.
    pub async fn insert_grant(
        conn: &mut PgConnection,
        context_id: &ContextId,
        tool: &str,
        granted_by: &UserId,
    ) -> SessionsResult<()> {
        sqlx::query!(
            r#"
            INSERT INTO session_tool_grants (context_id, tool, granted_by)
            VALUES ($1, $2, $3)
            ON CONFLICT (context_id, tool) DO NOTHING
            "#,
            context_id as _,
            tool,
            granted_by as _,
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    pub async fn find_grant(&self, context_id: &ContextId, tool: &str) -> SessionsResult<bool> {
        let granted = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM session_tool_grants WHERE context_id = $1 AND tool = $2
            ) AS "granted!"
            "#,
            context_id as _,
            tool,
        )
        .fetch_one(self.pool())
        .await?;
        Ok(granted)
    }
}
