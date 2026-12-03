//! The store-wide health figures: `v_brain_kind_health` per kind, the
//! caller's personal facts and the open proposals. The view is global; the
//! service decides who reads it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{FactKindId, UserId};
use systemprompt_models::brain::views::StatusCounts;
use systemprompt_traits::RepositoryError;

use super::facts::FactRepository;
use super::proposals::ProposalRepository;

/// One row of `v_brain_kind_health`.
#[derive(Debug, Clone, PartialEq)]
pub struct KindHealthRow {
    pub kind: FactKindId,
    pub counts: StatusCounts,
    pub review_due: i64,
    pub injected: i64,
    pub cited: i64,
    pub corrected: i64,
    pub cited_rate: Option<f64>,
    pub corrected_rate: Option<f64>,
    pub open_disputes: i64,
}

impl FactRepository {
    pub async fn list_kind_health(&self) -> Result<Vec<KindHealthRow>, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT kind AS "kind!: FactKindId", candidate AS "candidate!",
                      proposed AS "proposed!", confirmed AS "confirmed!",
                      disputed AS "disputed!", stale AS "stale!",
                      superseded AS "superseded!", retired AS "retired!",
                      review_due AS "review_due!", injected AS "injected!",
                      cited AS "cited!", corrected AS "corrected!",
                      cited_rate, corrected_rate, open_disputes AS "open_disputes!"
               FROM v_brain_kind_health ORDER BY kind"#
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| KindHealthRow {
                kind: row.kind,
                counts: StatusCounts {
                    candidate: row.candidate,
                    proposed: row.proposed,
                    confirmed: row.confirmed,
                    disputed: row.disputed,
                    stale: row.stale,
                    superseded: row.superseded,
                    retired: row.retired,
                },
                review_due: row.review_due,
                injected: row.injected,
                cited: row.cited,
                corrected: row.corrected,
                cited_rate: row.cited_rate,
                corrected_rate: row.corrected_rate,
                open_disputes: row.open_disputes,
            })
            .collect())
    }

    pub async fn count_personal(&self, owner: &UserId) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM brain_facts
               WHERE scope_level = 'user' AND scope_key = $1
                 AND status NOT IN ('superseded', 'retired')"#,
            owner as _,
        )
        .fetch_one(&*self.pools.read)
        .await?)
    }
}

impl ProposalRepository {
    pub async fn count_open(&self) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM brain_proposals WHERE status = 'open'"#
        )
        .fetch_one(&*self.pools.read)
        .await?)
    }
}
