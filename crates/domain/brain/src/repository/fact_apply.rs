//! [`FactRepository::apply`]: the single mutator of a stored fact.
//!
//! It updates the fact's projection, bumps its revision and appends the
//! revision row on the same connection, so a fact and its history never
//! disagree. A change that
//! touches the statement, fields, topics or importance (`Revised`,
//! `Merged`, `FieldsEdited`) also refreshes the derived indexes there,
//! unless the caller defers them to its set-based round
//! ([`Reindex::Deferred`]), in which case it reindexes the id itself. A
//! change to a status that holds no alias (stale, superseded, retired)
//! releases the fact's aliases to the newest live contributor on the
//! same connection, deferred or not. A `Rescoped` change moves the fact's
//! scope columns and rewrites its working-set rows there, so the fact
//! leaves its old audience's candidates and joins the new one's in the
//! transaction that records the revision, and the revision row records the
//! scope the fact left (read under the row lock) and the one it joined.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use sqlx::types::Json;
use systemprompt_identifiers::{BrainFactId, DocumentCommentId, DocumentId, DocumentRevisionId};
use systemprompt_models::brain::{FactRevision, FactScope, FactSource, ScopeMove, statement_hash};
use systemprompt_traits::RepositoryError;

use super::FactRepository;
use super::revisions::FactRevisionRepository;
use super::working_set::WorkingSetRepository;
use crate::index::{Reindex, holds_aliases, reindex_fact, release_alias_owners};
use crate::models::{FactChange, FieldMap, NewRevision, decode_scope_text, decode_status};

pub(super) struct SourceColumns<'a> {
    pub(super) kind: &'static str,
    pub(super) document_id: Option<&'a DocumentId>,
    pub(super) revision_id: Option<&'a DocumentRevisionId>,
    pub(super) comment_id: Option<&'a DocumentCommentId>,
}

impl<'a> SourceColumns<'a> {
    pub(super) const fn of(source: &'a FactSource) -> Self {
        let (revision_id, comment_id) = match source {
            FactSource::Document { revision_id, .. } => (Some(revision_id), None),
            FactSource::Comment { comment_id, .. } => (None, Some(comment_id)),
            _ => (None, None),
        };
        Self {
            kind: source.class().as_str(),
            document_id: source.document_id(),
            revision_id,
            comment_id,
        }
    }
}

#[derive(Default)]
struct Patch {
    statement: Option<String>,
    statement_hash: Option<String>,
    // JSON: the fact fields column stores the kind's declared field map.
    fields: Option<serde_json::Value>,
    // JSON: the source column stores the serialised `FactSource`.
    source: Option<serde_json::Value>,
    topics: Option<Vec<String>>,
    importance_base: Option<f64>,
    sets_review_after: bool,
    review_after: Option<DateTime<Utc>>,
}

impl Patch {
    fn of(change: &FactChange) -> Result<Self, RepositoryError> {
        Ok(match change {
            FactChange::Revised {
                statement,
                fields,
                source,
                topics,
                importance_base,
                review_after,
                ..
            } => Self {
                statement_hash: Some(statement_hash(statement)),
                statement: Some(statement.clone()),
                fields: Some(serde_json::Value::Object(fields.clone())),
                source: Some(serde_json::to_value(source)?),
                topics: Some(topic_strings(topics)),
                importance_base: Some(*importance_base),
                sets_review_after: true,
                review_after: *review_after,
            },
            FactChange::Confirmed { review_after, .. } => Self {
                sets_review_after: true,
                review_after: *review_after,
                ..Self::default()
            },
            FactChange::Merged { topics, .. } => Self {
                topics: Some(topic_strings(topics)),
                ..Self::default()
            },
            FactChange::FieldsEdited {
                statement, fields, ..
            } => Self {
                statement_hash: Some(statement_hash(statement)),
                statement: Some(statement.clone()),
                fields: Some(serde_json::Value::Object(fields.clone())),
                ..Self::default()
            },
            _ => Self::default(),
        })
    }
}

fn topic_strings(topics: &[systemprompt_identifiers::TopicId]) -> Vec<String> {
    topics.iter().map(|t| t.as_str().to_owned()).collect()
}

impl FactRepository {
    pub async fn apply(
        conn: &mut PgConnection,
        id: &BrainFactId,
        change: FactChange,
    ) -> Result<FactRevision, RepositoryError> {
        Self::apply_with(conn, id, change, Reindex::Now).await
    }

    pub async fn apply_with(
        conn: &mut PgConnection,
        id: &BrainFactId,
        change: FactChange,
        reindex: Reindex,
    ) -> Result<FactRevision, RepositoryError> {
        let patch = Patch::of(&change)?;
        let columns = revised_source(&change).map(SourceColumns::of);
        let confirmed_by = confirmed_by(&change);
        let row = sqlx::query!(
            r#"UPDATE brain_facts AS f SET
                   status = COALESCE($2, status),
                   statement = COALESCE($3, statement),
                   statement_hash = COALESCE($4, statement_hash),
                   fields = COALESCE($5, fields),
                   source = COALESCE($6, source),
                   source_kind = COALESCE($7, source_kind),
                   source_document_id = CASE WHEN $6::jsonb IS NULL THEN source_document_id ELSE $8 END,
                   source_revision_id = CASE WHEN $6::jsonb IS NULL THEN source_revision_id ELSE $9 END,
                   source_comment_id = CASE WHEN $6::jsonb IS NULL THEN source_comment_id ELSE $10 END,
                   topics = COALESCE($11, topics),
                   importance_base = COALESCE($12, importance_base),
                   review_after = CASE WHEN $13 THEN $14 ELSE review_after END,
                   confirmed_by = CASE WHEN $15::text IS NULL THEN confirmed_by ELSE $15 END,
                   confirmed_at = CASE WHEN $15::text IS NULL THEN confirmed_at ELSE now() END,
                   pinned = COALESCE($16, pinned),
                   review_notified_at = CASE WHEN $17 THEN now()
                                             WHEN $15::text IS NOT NULL THEN NULL
                                             ELSE review_notified_at END,
                   scope_level = COALESCE($18, f.scope_level),
                   scope_key = CASE WHEN $18::text IS NULL THEN f.scope_key ELSE $19 END,
                   revision = revision + 1,
                   updated_at = clock_timestamp()
               FROM (SELECT id, scope_level, scope_key FROM brain_facts
                     WHERE id = $1 FOR UPDATE) AS was
               WHERE f.id = was.id
               RETURNING f.revision, f.status, f.statement, f.fields AS "fields: Json<FieldMap>",
                         was.scope_level AS "was_scope_level!", was.scope_key AS "was_scope_key?""#,
            id as _,
            change.new_status().map(systemprompt_models::brain::FactStatus::as_str),
            patch.statement,
            patch.statement_hash,
            patch.fields,
            patch.source,
            columns.as_ref().map(|c| c.kind),
            columns.as_ref().and_then(|c| c.document_id) as _,
            columns.as_ref().and_then(|c| c.revision_id) as _,
            columns.as_ref().and_then(|c| c.comment_id) as _,
            patch.topics.as_deref(),
            patch.importance_base,
            patch.sets_review_after,
            patch.review_after,
            confirmed_by,
            change.new_pinned(),
            matches!(change, FactChange::ReviewDue),
            change.new_scope().map(|scope| scope.level().as_str()),
            change.new_scope().and_then(FactScope::key),
        )
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| RepositoryError::not_found("brain_fact", id))?;
        let moved = scope_move(&change, &row.was_scope_level, row.was_scope_key)?;
        let revision = FactRevisionRepository::insert(
            &mut *conn,
            &NewRevision {
                fact_id: id.clone(),
                revision: row.revision,
                change: change.revision_change(),
                actor: change.actor().cloned(),
                status: decode_status(&row.status)?,
                statement: row.statement,
                fields: row.fields.0,
                moved,
            },
        )
        .await?;
        Self::settle_indexes(conn, id, &change, reindex).await?;
        Ok(revision)
    }

    async fn settle_indexes(
        conn: &mut PgConnection,
        id: &BrainFactId,
        change: &FactChange,
        reindex: Reindex,
    ) -> Result<(), RepositoryError> {
        if reindex == Reindex::Now && reindexes(change) {
            reindex_fact(&mut *conn, id).await?;
        }
        if change.new_scope().is_some() {
            WorkingSetRepository::refresh(&mut *conn, id).await?;
        }
        if change
            .new_status()
            .is_some_and(|status| !holds_aliases(status))
        {
            release_alias_owners(conn, std::slice::from_ref(id)).await?;
        }
        Ok(())
    }
}

const fn revised_source(change: &FactChange) -> Option<&FactSource> {
    match change {
        FactChange::Revised { source, .. } => Some(source),
        _ => None,
    }
}

fn scope_move(
    change: &FactChange,
    was_level: &str,
    was_key: Option<String>,
) -> Result<Option<ScopeMove>, RepositoryError> {
    change
        .new_scope()
        .map(|to| {
            Ok(ScopeMove {
                from: Some(decode_scope_text(was_level, was_key)?),
                to: Some(to.clone()),
            })
        })
        .transpose()
}

fn confirmed_by(change: &FactChange) -> Option<&str> {
    match change {
        FactChange::Confirmed { by, .. } => Some(by.as_str()),
        _ => None,
    }
}

const fn reindexes(change: &FactChange) -> bool {
    matches!(
        change,
        FactChange::Revised { .. } | FactChange::Merged { .. } | FactChange::FieldsEdited { .. }
    )
}
