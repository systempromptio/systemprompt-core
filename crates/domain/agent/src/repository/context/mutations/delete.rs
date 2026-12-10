//! Context deletions.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::models::context::ContextKind;
use crate::repository::context::ContextRepository;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_traits::RepositoryError;

impl ContextRepository {
    pub async fn delete_context(
        &self,
        context_id: &ContextId,
        user_id: &UserId,
    ) -> Result<(), RepositoryError> {
        let result = sqlx::query!(
            "DELETE FROM user_contexts WHERE context_id = $1 AND user_id = $2",
            context_id as _,
            user_id as _
        )
        .execute(&*self.write_pool)
        .await?;

        if result.rows_affected() == 0 {
            return Err(RepositoryError::not_found(
                "context",
                format!("{context_id} for user {user_id}"),
            ));
        }

        Ok(())
    }

    // Why: the caller selects candidates across domains it may only read;
    // the agent-owned conditions are re-applied here so a context that gained
    // a message between the select and this delete is kept.
    pub async fn delete_empty_contexts(
        &self,
        context_ids: &[ContextId],
        older_than_hours: i64,
        excluded_kind: ContextKind,
    ) -> Result<u64, RepositoryError> {
        if context_ids.is_empty() {
            return Ok(0);
        }
        let result = sqlx::query!(
            r#"
            DELETE FROM user_contexts uc
            WHERE uc.context_id = ANY($1)
              AND NOT EXISTS (
                SELECT 1 FROM task_messages tm WHERE tm.context_id = uc.context_id
              )
              AND uc.created_at < NOW() - make_interval(hours => $2::int)
              AND (uc.kind != $3 OR uc.session_id IS NULL)
              AND uc.kind != $4
            "#,
            context_ids as _,
            i32::try_from(older_than_hours).unwrap_or(i32::MAX),
            excluded_kind as _,
            ContextKind::Session as _
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(result.rows_affected())
    }
}
