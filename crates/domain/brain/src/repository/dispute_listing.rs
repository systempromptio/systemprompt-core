//! The disputes as a person reads them: a keyset page, newest first,
//! optionally of one status. Which of them the reader may see is decided by
//! the service from the disputed facts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{BrainDisputeId, BrainFactId, UserId};
use systemprompt_traits::RepositoryError;

use super::disputes::DisputeRepository;
use crate::models::{DisputeStatus, RowCursor};

/// One stored dispute.
#[derive(Debug, Clone, PartialEq)]
pub struct DisputeRow {
    pub id: BrainDisputeId,
    pub fact_id: BrainFactId,
    // JSON: the conflicting candidate as the pipeline stored it.
    pub candidate: serde_json::Value,
    pub similarity: Option<f64>,
    pub reason: String,
    pub status: String,
    pub resolution: Option<String>,
    pub opened_at: DateTime<Utc>,
    pub resolved_by: Option<UserId>,
    pub resolved_at: Option<DateTime<Utc>>,
}

impl DisputeRepository {
    pub async fn list_page(
        &self,
        status: Option<DisputeStatus>,
        after: Option<&RowCursor>,
        limit: i64,
    ) -> Result<Vec<DisputeRow>, RepositoryError> {
        Ok(sqlx::query_as!(
            DisputeRow,
            r#"SELECT id AS "id: BrainDisputeId", fact_id AS "fact_id: BrainFactId", candidate,
                      similarity, reason, status, resolution, opened_at,
                      resolved_by AS "resolved_by: UserId", resolved_at
               FROM brain_disputes
               WHERE ($1::text IS NULL OR status = $1)
                 AND ($2::timestamptz IS NULL OR (opened_at, id) < ($2, $3::text))
               ORDER BY opened_at DESC, id DESC LIMIT $4"#,
            status.map(DisputeStatus::as_str),
            after.map(|c| c.at),
            after.map(|c| c.id.as_str()),
            limit,
        )
        .fetch_all(&*self.pools.read)
        .await?)
    }
}
