//! Reference resolution and prefix suggestions of
//! [`AiRequestAnalyticsRepository`]: one pasted id (request, trace, session
//! or context) to the request rows it names.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{AiRequestId, ContextId, SessionId, TraceId};
use systemprompt_traits::RepositoryError;

use super::AiRequestAnalyticsRepository;

/// Which `ai_requests` column a reference matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AiRequestReferenceKind {
    Request,
    Trace,
    Session,
    Context,
}

impl AiRequestReferenceKind {
    fn parse(kind: &str) -> Self {
        match kind {
            "request" => Self::Request,
            "trace" => Self::Trace,
            "session" => Self::Session,
            _ => Self::Context,
        }
    }
}

/// The earliest request a reference names, and what it matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiRequestReference {
    pub kind: AiRequestReferenceKind,
    pub id: AiRequestId,
    pub session_id: Option<SessionId>,
    pub trace_id: Option<TraceId>,
    pub context_id: ContextId,
}

/// A reference that starts with the typed prefix, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceSuggestion {
    pub kind: AiRequestReferenceKind,
    pub reference: String,
    pub last_at: Option<DateTime<Utc>>,
}

impl AiRequestAnalyticsRepository {
    pub async fn resolve_reference(
        &self,
        reference: &str,
    ) -> Result<Option<AiRequestReference>, RepositoryError> {
        let row = sqlx::query!(
            r#"
            SELECT
                CASE
                    WHEN r.id = $1 OR r.request_id = $1 THEN 'request'
                    WHEN r.trace_id = $1 THEN 'trace'
                    WHEN r.session_id = $1 OR r.client_session_id = $1 THEN 'session'
                    ELSE 'context'
                END AS "kind!",
                r.id AS "id: AiRequestId",
                r.session_id AS "session_id: SessionId",
                r.trace_id AS "trace_id: TraceId",
                r.context_id AS "context_id: ContextId"
            FROM ai_requests r
            WHERE r.id = $1 OR r.request_id = $1 OR r.trace_id = $1
               OR r.session_id = $1 OR r.client_session_id = $1 OR r.context_id = $1
            ORDER BY r.created_at ASC
            LIMIT 1
            "#,
            reference
        )
        .fetch_optional(self.pool.as_ref())
        .await?;
        Ok(row.map(|row| AiRequestReference {
            kind: AiRequestReferenceKind::parse(&row.kind),
            id: row.id,
            session_id: row.session_id,
            trace_id: row.trace_id,
            context_id: row.context_id,
        }))
    }

    pub async fn suggest_references(
        &self,
        prefix: &str,
        limit: i64,
    ) -> Result<Vec<ReferenceSuggestion>, RepositoryError> {
        let pattern = format!(
            "{}%",
            prefix
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let rows = sqlx::query!(
            r#"
            SELECT t.kind AS "kind!", t.reference AS "reference!", t.last_at
            FROM (
                SELECT 'request' AS kind, r.id AS reference, r.created_at AS last_at
                FROM ai_requests r WHERE r.id LIKE $1
                UNION ALL
                SELECT 'request', r.request_id, r.created_at
                FROM ai_requests r WHERE r.request_id LIKE $1
                UNION ALL
                SELECT 'trace', r.trace_id, MAX(r.created_at)
                FROM ai_requests r WHERE r.trace_id LIKE $1 GROUP BY r.trace_id
                UNION ALL
                SELECT 'session', r.session_id, MAX(r.created_at)
                FROM ai_requests r WHERE r.session_id LIKE $1 GROUP BY r.session_id
                UNION ALL
                SELECT 'context', r.context_id, MAX(r.created_at)
                FROM ai_requests r WHERE r.context_id LIKE $1 GROUP BY r.context_id
            ) t
            WHERE t.reference IS NOT NULL
            ORDER BY t.last_at DESC NULLS LAST
            LIMIT $2
            "#,
            pattern,
            limit
        )
        .fetch_all(self.pool.as_ref())
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| ReferenceSuggestion {
                kind: AiRequestReferenceKind::parse(&row.kind),
                reference: row.reference,
                last_at: row.last_at,
            })
            .collect())
    }
}
