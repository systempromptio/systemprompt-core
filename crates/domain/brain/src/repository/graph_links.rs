//! The subject graph's reads: the links of a set of facts, the live facts
//! that link any of a set of subjects, and the display names of subjects.
//! Visibility is the service's: these return candidates, never an answer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use sqlx::PgExecutor;
use systemprompt_identifiers::BrainFactId;
use systemprompt_models::brain::SubjectKey;
use systemprompt_traits::RepositoryError;

use super::links::{FactLink, FactLinkRepository};
use super::subjects::SubjectRepository;

impl FactLinkRepository {
    pub async fn list_for_facts(
        executor: impl PgExecutor<'_>,
        ids: &[BrainFactId],
    ) -> Result<Vec<(BrainFactId, FactLink)>, RepositoryError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            r#"SELECT fact_id AS "fact_id: BrainFactId", subject_kind, subject_id, via_field
               FROM brain_fact_links WHERE fact_id = ANY($1)
               ORDER BY fact_id, via_field, subject_kind, subject_id"#,
            ids as _,
        )
        .fetch_all(executor)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                (
                    row.fact_id,
                    FactLink {
                        subject: SubjectKey::new(row.subject_kind, row.subject_id),
                        via_field: row.via_field,
                    },
                )
            })
            .collect())
    }

    pub async fn list_live_facts_linking(
        executor: impl PgExecutor<'_>,
        subjects: &[SubjectKey],
        limit: i64,
    ) -> Result<Vec<BrainFactId>, RepositoryError> {
        if subjects.is_empty() {
            return Ok(Vec::new());
        }
        let kinds: Vec<String> = subjects.iter().map(|s| s.kind.clone()).collect();
        let ids: Vec<String> = subjects.iter().map(|s| s.id.clone()).collect();
        Ok(sqlx::query_scalar!(
            r#"SELECT f.id AS "id: BrainFactId" FROM brain_facts f
               WHERE f.status IN ('candidate', 'proposed', 'confirmed', 'disputed', 'stale')
                 AND EXISTS (
                     SELECT 1 FROM brain_fact_links l
                     JOIN unnest($1::text[], $2::text[]) AS s(kind, id)
                       ON s.kind = l.subject_kind AND s.id = l.subject_id
                     WHERE l.fact_id = f.id)
               ORDER BY f.updated_at DESC, f.id DESC LIMIT $3"#,
            &kinds,
            &ids,
            limit,
        )
        .fetch_all(executor)
        .await?)
    }
}

impl SubjectRepository {
    pub async fn list_display_names(
        &self,
        subjects: &[SubjectKey],
    ) -> Result<BTreeMap<SubjectKey, String>, RepositoryError> {
        if subjects.is_empty() {
            return Ok(BTreeMap::new());
        }
        let kinds: Vec<String> = subjects.iter().map(|s| s.kind.clone()).collect();
        let ids: Vec<String> = subjects.iter().map(|s| s.id.clone()).collect();
        let rows = sqlx::query!(
            r#"SELECT b.subject_kind, b.subject_id, b.display_name AS "display_name!"
               FROM brain_subjects b
               JOIN unnest($1::text[], $2::text[]) AS s(kind, id)
                 ON s.kind = b.subject_kind AND s.id = b.subject_id
               WHERE b.display_name IS NOT NULL"#,
            &kinds,
            &ids,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                (
                    SubjectKey::new(row.subject_kind, row.subject_id),
                    row.display_name,
                )
            })
            .collect())
    }
}
