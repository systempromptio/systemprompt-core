//! Recall usage over a window on two dimensions: facts given, cited and
//! corrected, one cell per principal or agent (over the receipts) and kind
//! or topic (over the facts the receipts injected). Given follows the rule
//! of the one-dimension reads: the recall was not skipped and spent tokens.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::UserId;
use systemprompt_models::brain::views::{StatsBy, StatsCell};
use systemprompt_models::brain::{CITED_IN_RESPONSE, USER_CORRECTED_FACT};
use systemprompt_traits::RepositoryError;

use super::recalls::RecallRepository;

impl RecallRepository {
    pub async fn list_cell_stats(
        &self,
        by: StatsBy,
        then: StatsBy,
        principal: Option<&UserId>,
        since: DateTime<Utc>,
    ) -> Result<Vec<StatsCell>, RepositoryError> {
        let rows = sqlx::query!(
            r#"WITH r AS (
                   SELECT id, principal_user_id, agent, injected FROM brain_recalls
                   WHERE created_at >= $2 AND ($1::text IS NULL OR principal_user_id = $1)
                     AND skipped IS NULL AND tokens > 0
                     AND ($5::text <> 'agent' OR agent IS NOT NULL)
               ),
               g AS (
                   SELECT r.id AS recall_id, r.principal_user_id, r.agent,
                          e.value->>'id' AS fact_id
                   FROM r, jsonb_array_elements(r.injected) e
               ),
               o AS (
                   SELECT recall_id, fact_id,
                          bool_or(signal = $3) AS cited,
                          bool_or(signal = $4) AS corrected
                   FROM brain_outcomes WHERE recall_id IN (SELECT id FROM r)
                   GROUP BY recall_id, fact_id
               )
               SELECT CASE WHEN $5::text = 'agent' THEN g.agent ELSE g.principal_user_id END AS "key!",
                      CASE WHEN $5::text = 'agent' THEN g.agent
                           ELSE COALESCE(u.display_name, u.full_name, u.name, g.principal_user_id)
                      END AS "label!",
                      CASE WHEN $6::text = 'topic' THEN t.topic ELSE f.kind END AS "then_key!",
                      count(*)::bigint AS "given!",
                      count(*) FILTER (WHERE o.cited)::bigint AS "cited!",
                      count(*) FILTER (WHERE o.corrected)::bigint AS "corrected!"
               FROM g
               JOIN brain_facts f ON f.id = g.fact_id
               LEFT JOIN o ON o.recall_id = g.recall_id AND o.fact_id = g.fact_id
               LEFT JOIN users u ON u.id = g.principal_user_id
               LEFT JOIN LATERAL unnest(
                   CASE WHEN $6::text = 'topic' THEN f.topics ELSE ARRAY[NULL::text] END
               ) t(topic) ON true
               WHERE $6::text <> 'topic' OR t.topic IS NOT NULL
               GROUP BY 1, 2, 3
               ORDER BY 1, 4 DESC, 3"#,
            principal as _,
            since,
            CITED_IN_RESPONSE,
            USER_CORRECTED_FACT,
            by.as_str(),
            then.as_str(),
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| StatsCell {
                key: row.key,
                label: row.label,
                then_label: row.then_key.clone(),
                then_key: row.then_key,
                given: row.given,
                cited: row.cited,
                corrected: row.corrected,
            })
            .collect())
    }
}
