//! Recall usage over a window: facts given and held back, and the
//! citations and corrections observed on them, grouped by day, principal or
//! agent over the receipts, or by kind or topic over the facts the receipts
//! injected, the held-back counts by reason, and per fact how often it was
//! given and cited. A principal row is labelled with the principal's id;
//! the brain reads no other domain's table, so the caller resolves names.
//! A fact counts as given when
//! its recall was not skipped and spent tokens, the rule the usage job uses,
//! so a same-turn reuse is not a second gift.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::UserId;
use systemprompt_models::brain::views::{StatsBy, StatsRow};
use systemprompt_models::brain::{CITED_IN_RESPONSE, USER_CORRECTED_FACT};
use systemprompt_traits::RepositoryError;

use super::recalls::RecallRepository;

pub const STATS_ALL: &str = "all";

impl RecallRepository {
    pub async fn list_receipt_stats(
        &self,
        group: &str,
        principal: Option<&UserId>,
        since: DateTime<Utc>,
    ) -> Result<Vec<StatsRow>, RepositoryError> {
        let rows = sqlx::query!(
            r#"WITH r AS (
                   SELECT id, created_at, principal_user_id, agent, injected, withheld
                   FROM brain_recalls
                   WHERE created_at >= $2 AND ($1::text IS NULL OR principal_user_id = $1)
                     AND skipped IS NULL AND tokens > 0
                     AND ($5::text <> 'agent' OR agent IS NOT NULL)
               ),
               o AS (
                   SELECT recall_id,
                          count(*) FILTER (WHERE signal = $3) AS cited,
                          count(*) FILTER (WHERE signal = $4) AS corrected
                   FROM brain_outcomes WHERE recall_id IN (SELECT id FROM r)
                   GROUP BY recall_id
               )
               SELECT CASE $5::text
                          WHEN 'day' THEN to_char(r.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD')
                          WHEN 'principal' THEN r.principal_user_id
                          WHEN 'agent' THEN r.agent
                          ELSE ''
                      END AS "key!",
                      CASE $5::text
                          WHEN 'principal' THEN r.principal_user_id
                          WHEN 'day' THEN to_char(r.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD')
                          WHEN 'agent' THEN r.agent
                          ELSE ''
                      END AS "label!",
                      COALESCE(SUM(jsonb_array_length(r.injected)), 0)::bigint AS "given!",
                      COALESCE(SUM((SELECT COALESCE(SUM(w.value::bigint), 0)
                                    FROM jsonb_each_text(r.withheld) w)), 0)::bigint AS "held!",
                      COALESCE(SUM(o.cited), 0)::bigint AS "cited!",
                      COALESCE(SUM(o.corrected), 0)::bigint AS "corrected!"
               FROM r
               LEFT JOIN o ON o.recall_id = r.id
               GROUP BY 1, 2
               ORDER BY 1"#,
            principal as _,
            since,
            CITED_IN_RESPONSE,
            USER_CORRECTED_FACT,
            group,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| StatsRow {
                key: row.key,
                label: row.label,
                given: row.given,
                held: row.held,
                cited: row.cited,
                corrected: row.corrected,
            })
            .collect())
    }

    pub async fn list_fact_stats(
        &self,
        by: StatsBy,
        principal: Option<&UserId>,
        since: DateTime<Utc>,
    ) -> Result<Vec<StatsRow>, RepositoryError> {
        let rows = sqlx::query!(
            r#"WITH r AS (
                   SELECT id, injected FROM brain_recalls
                   WHERE created_at >= $2 AND ($1::text IS NULL OR principal_user_id = $1)
                     AND skipped IS NULL AND tokens > 0
               ),
               g AS (
                   SELECT r.id AS recall_id, e.value->>'id' AS fact_id
                   FROM r, jsonb_array_elements(r.injected) e
               ),
               o AS (
                   SELECT recall_id, fact_id,
                          bool_or(signal = $3) AS cited,
                          bool_or(signal = $4) AS corrected
                   FROM brain_outcomes WHERE recall_id IN (SELECT id FROM r)
                   GROUP BY recall_id, fact_id
               )
               SELECT CASE WHEN $5::text = 'topic' THEN t.topic ELSE f.kind END AS "key!",
                      count(*)::bigint AS "given!",
                      count(*) FILTER (WHERE o.cited)::bigint AS "cited!",
                      count(*) FILTER (WHERE o.corrected)::bigint AS "corrected!"
               FROM g
               JOIN brain_facts f ON f.id = g.fact_id
               LEFT JOIN o ON o.recall_id = g.recall_id AND o.fact_id = g.fact_id
               LEFT JOIN LATERAL unnest(
                   CASE WHEN $5::text = 'topic' THEN f.topics ELSE ARRAY[NULL::text] END
               ) t(topic) ON true
               WHERE $5::text <> 'topic' OR t.topic IS NOT NULL
               GROUP BY 1
               ORDER BY 2 DESC, 1"#,
            principal as _,
            since,
            CITED_IN_RESPONSE,
            USER_CORRECTED_FACT,
            by.as_str(),
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| StatsRow {
                label: row.key.clone(),
                key: row.key,
                given: row.given,
                held: 0,
                cited: row.cited,
                corrected: row.corrected,
            })
            .collect())
    }

    pub async fn list_withheld_since(
        &self,
        principal: Option<&UserId>,
        since: DateTime<Utc>,
    ) -> Result<Vec<(String, i64)>, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT w.key AS "reason!", COALESCE(SUM(w.value::bigint), 0)::bigint AS "count!"
               FROM brain_recalls r, jsonb_each_text(r.withheld) w
               WHERE r.created_at >= $2 AND ($1::text IS NULL OR r.principal_user_id = $1)
                 AND r.skipped IS NULL AND r.tokens > 0
               GROUP BY w.key
               ORDER BY 2 DESC, 1"#,
            principal as _,
            since,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| (row.reason, row.count))
            .collect())
    }

    pub async fn list_fact_use_since(
        &self,
        fact_ids: &[String],
        principal: Option<&UserId>,
        since: DateTime<Utc>,
    ) -> Result<Vec<(String, i64, i64)>, RepositoryError> {
        if fact_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            r#"WITH g AS (
                   SELECT r.id AS recall_id, e.value->>'id' AS fact_id
                   FROM brain_recalls r, jsonb_array_elements(r.injected) e
                   WHERE r.created_at >= $2 AND r.skipped IS NULL AND r.tokens > 0
                     AND e.value->>'id' = ANY($1)
                     AND ($4::text IS NULL OR r.principal_user_id = $4)
               )
               SELECT g.fact_id AS "fact_id!",
                      count(*)::bigint AS "given!",
                      count(o.id)::bigint AS "cited!"
               FROM g
               LEFT JOIN brain_outcomes o
                   ON o.recall_id = g.recall_id AND o.fact_id = g.fact_id AND o.signal = $3
               GROUP BY g.fact_id"#,
            fact_ids,
            since,
            CITED_IN_RESPONSE,
            principal as _,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| (row.fact_id, row.given, row.cited))
            .collect())
    }
}
