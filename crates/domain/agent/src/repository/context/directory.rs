//! Estate-wide context reads for administration: contexts by id regardless
//! of owner, and reference suggestions over context and session ids.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{ContextId, SessionId, UserId};
use systemprompt_traits::RepositoryError;

use super::ContextRepository;

/// One `user_contexts` row with the session it was opened in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextRecord {
    pub context_id: ContextId,
    pub user_id: UserId,
    pub session_id: Option<SessionId>,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextReferenceKind {
    Context,
    Session,
}

/// A context or session id that starts with the typed prefix, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextReferenceSuggestion {
    pub kind: ContextReferenceKind,
    pub reference: String,
    pub last_at: Option<DateTime<Utc>>,
}

impl ContextRepository {
    pub async fn list_records(
        &self,
        context_ids: &[ContextId],
    ) -> Result<Vec<ContextRecord>, RepositoryError> {
        Ok(sqlx::query_as!(
            ContextRecord,
            r#"SELECT context_id AS "context_id: ContextId", user_id AS "user_id: UserId",
                      session_id AS "session_id: SessionId", name, created_at, updated_at
               FROM user_contexts
               WHERE context_id = ANY($1)
               ORDER BY created_at"#,
            context_ids as _
        )
        .fetch_all(&*self.pool)
        .await?)
    }

    pub async fn suggest_references(
        &self,
        prefix: &str,
        limit: i64,
    ) -> Result<Vec<ContextReferenceSuggestion>, RepositoryError> {
        let pattern = format!(
            "{}%",
            prefix
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let rows = sqlx::query!(
            r#"SELECT is_session AS "is_session!", reference AS "reference!", last_at
               FROM (
                   SELECT TRUE AS is_session, session_id AS reference, MAX(created_at) AS last_at
                   FROM user_contexts WHERE session_id LIKE $1 GROUP BY session_id
                   UNION ALL
                   SELECT FALSE, context_id, MAX(created_at) FROM user_contexts
                   WHERE context_id LIKE $1 GROUP BY context_id
               ) t
               WHERE reference IS NOT NULL
               ORDER BY last_at DESC NULLS LAST
               LIMIT $2"#,
            pattern,
            limit
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| ContextReferenceSuggestion {
                kind: if r.is_session {
                    ContextReferenceKind::Session
                } else {
                    ContextReferenceKind::Context
                },
                reference: r.reference,
                last_at: r.last_at,
            })
            .collect())
    }
}
