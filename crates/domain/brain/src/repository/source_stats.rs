//! Where facts come from: facts added per week by origin, per source kind
//! (added, added this week, confirmed, last added), the facts waiting for a
//! person, and per event kind the capture results (last finished, failed or
//! abandoned this week). Counts are store-wide and carry no fact content.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, NaiveDate, Utc};
use systemprompt_models::brain::views::SourceWeek;
use systemprompt_traits::RepositoryError;

use super::facts::FactRepository;

/// One fact source kind's counts over the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceKindCounts {
    pub source_kind: String,
    pub added: i64,
    pub added_week: i64,
    pub confirmed: i64,
    pub last_added: Option<DateTime<Utc>>,
}

/// One capture event kind's results over the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventKindRuns {
    pub event_kind: String,
    pub last_finished: Option<DateTime<Utc>>,
    pub failed_week: i64,
}

impl FactRepository {
    pub async fn list_added_by_week(
        &self,
        since: DateTime<Utc>,
    ) -> Result<Vec<SourceWeek>, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT date_trunc('week', created_at AT TIME ZONE 'UTC')::date AS "start!: NaiveDate",
                      count(*) FILTER (WHERE source_kind = 'entered_by') AS "entered!",
                      count(*) FILTER (WHERE source_kind IN ('document', 'comment')) AS "document!",
                      count(*) FILTER (WHERE source_kind IN ('external', 'aggregate')) AS "feed!",
                      count(*) FILTER (WHERE source_kind IN ('session', 'run')) AS "agent!"
               FROM brain_facts WHERE created_at >= $1
               GROUP BY 1 ORDER BY 1"#,
            since,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| SourceWeek {
                start: row.start,
                entered: row.entered,
                document: row.document,
                feed: row.feed,
                agent: row.agent,
            })
            .collect())
    }

    pub async fn list_source_kind_counts(
        &self,
        since: DateTime<Utc>,
        week: DateTime<Utc>,
    ) -> Result<Vec<SourceKindCounts>, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT source_kind,
                      count(*) AS "added!",
                      count(*) FILTER (WHERE created_at >= $2) AS "added_week!",
                      count(*) FILTER (WHERE status = 'confirmed' OR confirmed_at IS NOT NULL)
                          AS "confirmed!",
                      max(created_at) AS last_added
               FROM brain_facts WHERE created_at >= $1
               GROUP BY source_kind"#,
            since,
            week,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| SourceKindCounts {
                source_kind: row.source_kind,
                added: row.added,
                added_week: row.added_week,
                confirmed: row.confirmed,
                last_added: row.last_added,
            })
            .collect())
    }

    pub async fn count_waiting(&self) -> Result<i64, RepositoryError> {
        let waiting = sqlx::query_scalar!(
            r#"SELECT count(*) AS "waiting!" FROM brain_facts WHERE status = 'proposed'"#
        )
        .fetch_one(&*self.pools.read)
        .await?;
        Ok(waiting)
    }

    pub async fn list_event_kind_runs(
        &self,
        since: DateTime<Utc>,
        week: DateTime<Utc>,
    ) -> Result<Vec<EventKindRuns>, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT event_kind,
                      max(finished_at) AS last_finished,
                      count(*) FILTER (WHERE outcome IN ('failed', 'abandoned')
                                         AND claimed_at >= $2) AS "failed_week!"
               FROM brain_event_results WHERE claimed_at >= $1
               GROUP BY event_kind"#,
            since,
            week,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| EventKindRuns {
                event_kind: row.event_kind,
                last_finished: row.last_finished,
                failed_week: row.failed_week,
            })
            .collect())
    }
}
