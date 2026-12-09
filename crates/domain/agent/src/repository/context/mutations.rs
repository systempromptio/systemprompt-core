//! Context insert/update/delete mutations.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use sqlx::PgConnection;

use super::ContextRepository;
use crate::models::context::ContextKind;
use crate::repository::OwnedContext;
use systemprompt_identifiers::{ContextId, SessionId, UserId};
use systemprompt_traits::RepositoryError;

const CONTEXT_TOUCH_INTERVAL_SECS: f64 = 60.0;

impl ContextRepository {
    pub async fn create_context(
        &self,
        user_id: &UserId,
        session_id: Option<&SessionId>,
        name: &str,
        kind: ContextKind,
    ) -> Result<ContextId, RepositoryError> {
        let context_id = ContextId::generate();
        let now = Utc::now();

        sqlx::query!(
            "INSERT INTO user_contexts (context_id, user_id, session_id, name, kind, created_at, \
             updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $6)",
            context_id as _,
            user_id as _,
            session_id as _,
            name,
            kind as _,
            now
        )
        .execute(&*self.write_pool)
        .await?;

        Ok(context_id)
    }

    // Why: the context id derives from caller-supplied metadata, so the
    // touch is scoped to the owning user — another user's call on the same id
    // must be a no-op rather than a write into their row. The gateway calls
    // this on every turn, so an owned row is only rewritten when its
    // `updated_at` is older than `CONTEXT_TOUCH_INTERVAL_SECS` or it lacks a
    // session; otherwise the statement writes nothing and flushes no WAL.
    pub async fn ensure_context(
        &self,
        params: &systemprompt_traits::EnsureContextParams<'_>,
        kind: ContextKind,
    ) -> Result<(), RepositoryError> {
        let context_id = params.context_id;
        let user_id = params.user_id;
        let now = Utc::now();

        let owned = sqlx::query_scalar!(
            r#"WITH inserted AS (
                INSERT INTO user_contexts (context_id, user_id, session_id, name, kind,
                                           created_at, updated_at)
                VALUES ($1, $2, $3, $4, $5, $6, $6)
                ON CONFLICT (context_id) DO NOTHING
                RETURNING 1
            ), touched AS (
                UPDATE user_contexts
                SET updated_at = $6,
                    session_id = COALESCE(user_contexts.session_id, $3)
                WHERE context_id = $1
                  AND user_id = $2
                  AND NOT EXISTS (SELECT 1 FROM inserted)
                  AND (updated_at < $6 - make_interval(secs => $7)
                       OR (session_id IS NULL AND $3::text IS NOT NULL))
                RETURNING 1
            )
            SELECT (EXISTS (SELECT 1 FROM inserted)
                    OR EXISTS (SELECT 1 FROM touched)
                    OR EXISTS (SELECT 1 FROM user_contexts
                               WHERE context_id = $1 AND user_id = $2)) AS "owned!""#,
            context_id as _,
            user_id as _,
            params.session_id as _,
            params.name,
            kind as _,
            now,
            CONTEXT_TOUCH_INTERVAL_SECS,
        )
        .fetch_one(&*self.write_pool)
        .await?;

        // Why: a row a concurrent first turn inserted after this statement's
        // snapshot is invisible to its ownership probe, so a negative answer
        // is re-read before it becomes a denial.
        if owned || self.is_context_owned_by(context_id, user_id).await? {
            return Ok(());
        }
        Err(RepositoryError::not_found(
            "context",
            format!("{context_id} for user {user_id}"),
        ))
    }

    /// Registers a session's context to the session's owner, on the caller's
    /// connection so the row commits or rolls back with the session record
    /// it belongs to.
    ///
    /// An existing row is never changed. A context another user owns is
    /// reported as not found, as [`ContextRepository::ensure_context`]
    /// reports it.
    pub async fn ensure_session_context(
        conn: &mut PgConnection,
        context_id: &ContextId,
        user_id: &UserId,
        name: &str,
    ) -> Result<(), RepositoryError> {
        let owned = sqlx::query_scalar!(
            r#"WITH inserted AS (
                INSERT INTO user_contexts (context_id, user_id, name, kind, created_at, updated_at)
                VALUES ($1, $2, $3, $4, NOW(), NOW())
                ON CONFLICT (context_id) DO NOTHING
                RETURNING 1
            )
            SELECT (EXISTS (SELECT 1 FROM inserted)
                    OR EXISTS (SELECT 1 FROM user_contexts
                               WHERE context_id = $1 AND user_id = $2)) AS "owned!""#,
            context_id as _,
            user_id as _,
            name,
            ContextKind::Session as _,
        )
        .fetch_one(&mut *conn)
        .await?;
        if owned {
            return Ok(());
        }
        Err(RepositoryError::not_found(
            "context",
            format!("{context_id} for user {user_id}"),
        ))
    }

    /// Renames a session's context with its session, on the caller's
    /// connection. Only a context of kind `session` its owner holds is
    /// renamed; any other is left as it is.
    pub async fn update_session_context_name(
        conn: &mut PgConnection,
        context_id: &ContextId,
        user_id: &UserId,
        name: &str,
    ) -> Result<(), RepositoryError> {
        sqlx::query!(
            r#"UPDATE user_contexts SET name = $3, updated_at = NOW()
               WHERE context_id = $1 AND user_id = $2 AND kind = $4 AND name <> $3"#,
            context_id as _,
            user_id as _,
            name,
            ContextKind::Session as _,
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    async fn is_context_owned_by(
        &self,
        context_id: &ContextId,
        user_id: &UserId,
    ) -> Result<bool, RepositoryError> {
        let owned = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM user_contexts
                              WHERE context_id = $1 AND user_id = $2) AS "owned!""#,
            context_id as _,
            user_id as _,
        )
        .fetch_one(&*self.write_pool)
        .await?;
        Ok(owned)
    }

    // Why: the legacy context is the one row whose owner may be rebound — it is
    // system-owned and adopted by whichever admin the current profile names.
    // The id is fixed here so no caller can use this path to reassign another
    // user's context.
    pub async fn ensure_legacy_context(
        &self,
        system_admin: &UserId,
    ) -> Result<(), RepositoryError> {
        let now = Utc::now();
        let legacy = ContextId::legacy_context_row();
        sqlx::query!(
            "INSERT INTO user_contexts (context_id, user_id, session_id, name, kind, created_at, \
             updated_at)
             VALUES ($1, $2, NULL, $3, $4, $5, $5)
             ON CONFLICT (context_id) DO UPDATE
             SET user_id = EXCLUDED.user_id,
                 updated_at = EXCLUDED.updated_at",
            legacy as _,
            system_admin as _,
            "Legacy (pre-context)",
            ContextKind::Legacy as _,
            now
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }

    pub async fn get_or_create_cli_context(
        &self,
        user_id: &UserId,
        session_id: &SessionId,
        name: &str,
    ) -> Result<ContextId, RepositoryError> {
        let now = Utc::now();

        let adopted = sqlx::query_scalar!(
            r#"UPDATE user_contexts SET session_id = $1, updated_at = $2
             WHERE context_id = (
                 SELECT context_id FROM user_contexts
                 WHERE user_id = $3 AND kind = $4 AND name = $5
                 ORDER BY updated_at DESC LIMIT 1
             )
             RETURNING context_id"#,
            session_id as _,
            now,
            user_id as _,
            ContextKind::CliSession as _,
            name
        )
        .fetch_optional(&*self.write_pool)
        .await?;

        match adopted {
            Some(context_id) => {
                ContextId::try_new(context_id).map_err(|e| RepositoryError::decode("context_id", e))
            },
            None => {
                self.create_context(user_id, Some(session_id), name, ContextKind::CliSession)
                    .await
            },
        }
    }

    pub async fn validate_context_ownership(
        &self,
        context_id: &ContextId,
        user_id: &UserId,
    ) -> Result<(), RepositoryError> {
        self.owned_context(context_id, user_id).await.map(|_| ())
    }

    pub async fn owned_context(
        &self,
        context_id: &ContextId,
        user_id: &UserId,
    ) -> Result<OwnedContext, RepositoryError> {
        let result = sqlx::query_scalar!(
            r#"SELECT context_id as "context_id!: ContextId" FROM user_contexts
            WHERE context_id = $1 AND user_id = $2"#,
            context_id as _,
            user_id as _
        )
        .fetch_optional(&*self.pool)
        .await?;

        result
            .map(|owned_id| OwnedContext::new(owned_id, user_id.clone()))
            .ok_or_else(|| {
                RepositoryError::not_found("context", format!("{context_id} for user {user_id}"))
            })
    }

    pub async fn update_context_name(
        &self,
        context_id: &ContextId,
        user_id: &UserId,
        name: &str,
    ) -> Result<(), RepositoryError> {
        let now = Utc::now();

        let result = sqlx::query!(
            "UPDATE user_contexts SET name = $1, updated_at = $2
             WHERE context_id = $3 AND user_id = $4",
            name,
            now,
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
