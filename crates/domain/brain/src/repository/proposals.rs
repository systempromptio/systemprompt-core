//! [`ProposalRepository`]: proposals analyses draft, and the person's
//! decision on each; nothing here applies a proposal.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::PgExecutor;
use systemprompt_identifiers::{BrainProposalId, UserId};
use systemprompt_models::brain::{
    BrainProposal, ProposalBody, ProposalKind, ProposalReplayReport, ProposalStatus, StoredBody,
};
use systemprompt_traits::RepositoryError;

use super::Pools;
use crate::models::NewProposal;

struct ProposalRow {
    id: BrainProposalId,
    analysis: String,
    kind: String,
    status: String,
    summary: String,
    // JSON: the body column stores the analysis's typed draft.
    body: serde_json::Value,
    created_at: DateTime<Utc>,
    decided_by: Option<UserId>,
    decided_at: Option<DateTime<Utc>>,
}

impl TryFrom<ProposalRow> for BrainProposal {
    type Error = RepositoryError;

    fn try_from(row: ProposalRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            body: decode_body(row.analysis, row.kind, row.body)?,
            status: decode_enum::<ProposalStatus>("status", row.status)?,
            summary: row.summary,
            created_at: row.created_at,
            decided_by: row.decided_by,
            decided_at: row.decided_at,
        })
    }
}

struct ReplayRow {
    analysis: String,
    kind: String,
    status: String,
    // JSON: the body column stores the analysis's typed draft.
    body: serde_json::Value,
    // JSON: the replay column stores the last `ProposalReplayReport`.
    replay: Option<serde_json::Value>,
}

/// A proposal as a replay reads it.
///
/// Where it stands, the change it carries and the report its last replay
/// stored; a stored report that no longer decodes is logged and read as
/// absent, so the replay runs again.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredProposal {
    pub status: ProposalStatus,
    pub body: ProposalBody,
    pub report: Option<ProposalReplayReport>,
}

impl TryFrom<ReplayRow> for StoredProposal {
    type Error = RepositoryError;

    fn try_from(row: ReplayRow) -> Result<Self, Self::Error> {
        Ok(Self {
            status: decode_enum::<ProposalStatus>("status", row.status)?,
            body: decode_body(row.analysis, row.kind, row.body)?,
            report: row.replay.and_then(decode_report),
        })
    }
}

// JSON: the stored replay report column, decoded into its typed form here.
fn decode_report(stored: serde_json::Value) -> Option<ProposalReplayReport> {
    match serde_json::from_value(stored) {
        Ok(report) => Some(report),
        Err(error) => {
            tracing::warn!(error = %error, "Stored brain proposal replay no longer decodes; it is recomputed");
            None
        },
    }
}

fn decode_body(
    analysis: String,
    kind: String,
    // JSON: the stored proposal body column, decoded into its typed form here.
    body: serde_json::Value,
) -> Result<ProposalBody, RepositoryError> {
    let stored = StoredBody {
        analysis,
        kind: decode_enum::<ProposalKind>("kind", kind)?,
        body,
    };
    ProposalBody::try_from(stored).map_err(|e| RepositoryError::decode("body", e))
}

fn decode_enum<T: serde::de::DeserializeOwned>(
    field: &'static str,
    value: String,
) -> Result<T, RepositoryError> {
    serde_json::from_value(serde_json::Value::String(value))
        .map_err(|e| RepositoryError::decode(field, e))
}

fn encode_enum<T: serde::Serialize>(value: T) -> Result<String, RepositoryError> {
    match serde_json::to_value(value)? {
        serde_json::Value::String(text) => Ok(text),
        _ => Err(RepositoryError::invalid_argument(
            "enum",
            "not a unit variant",
        )),
    }
}

#[derive(Debug, Clone)]
pub struct ProposalRepository {
    pub(super) pools: Pools,
}

impl ProposalRepository {
    pub(crate) const fn new(pools: Pools) -> Self {
        Self { pools }
    }

    pub async fn insert(
        executor: impl PgExecutor<'_>,
        proposal: &NewProposal,
    ) -> Result<BrainProposalId, RepositoryError> {
        let id = BrainProposalId::generate();
        sqlx::query!(
            "INSERT INTO brain_proposals (id, analysis, kind, summary, body)
             VALUES ($1, $2, $3, $4, $5)",
            id as _,
            proposal.body.analysis(),
            encode_enum(proposal.body.kind())?,
            proposal.summary,
            proposal.body.content()?,
        )
        .execute(executor)
        .await?;
        Ok(id)
    }

    pub async fn decide(
        executor: impl PgExecutor<'_>,
        id: &BrainProposalId,
        status: ProposalStatus,
        by: &UserId,
    ) -> Result<bool, RepositoryError> {
        let result = sqlx::query!(
            "UPDATE brain_proposals SET status = $2, decided_by = $3, decided_at = now()
             WHERE id = $1 AND status = 'open'",
            id as _,
            encode_enum(status)?,
            by as _,
        )
        .execute(executor)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn attach_replay(
        executor: impl PgExecutor<'_>,
        id: &BrainProposalId,
        report: &ProposalReplayReport,
    ) -> Result<bool, RepositoryError> {
        // JSON: the replay column stores the serialised `ProposalReplayReport`.
        let report = serde_json::to_value(report)?;
        let result = sqlx::query!(
            "UPDATE brain_proposals SET replay = $2 WHERE id = $1",
            id as _,
            report,
        )
        .execute(executor)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn exists(
        executor: impl PgExecutor<'_>,
        id: &BrainProposalId,
    ) -> Result<bool, RepositoryError> {
        let found = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM brain_proposals WHERE id = $1) AS "found!""#,
            id as _,
        )
        .fetch_one(executor)
        .await?;
        Ok(found)
    }

    pub async fn replay_of(
        &self,
        id: &BrainProposalId,
    ) -> Result<Option<StoredProposal>, RepositoryError> {
        sqlx::query_as!(
            ReplayRow,
            "SELECT analysis, kind, status, body, replay FROM brain_proposals WHERE id = $1",
            id as _,
        )
        .fetch_optional(&*self.pools.write)
        .await?
        .map(StoredProposal::try_from)
        .transpose()
    }

    pub async fn list_open(&self, limit: i64) -> Result<Vec<BrainProposal>, RepositoryError> {
        sqlx::query_as!(
            ProposalRow,
            r#"SELECT id AS "id: BrainProposalId", analysis, kind, status, summary, body,
                      created_at, decided_by AS "decided_by: UserId", decided_at
               FROM brain_proposals WHERE status = 'open'
               ORDER BY created_at DESC, id LIMIT $1"#,
            limit,
        )
        .fetch_all(&*self.pools.read)
        .await?
        .into_iter()
        .map(BrainProposal::try_from)
        .collect()
    }
}
