//! [`ExtractionRepository`]: one row per extraction call, keyed so a replay
//! of the same event under the same pipeline version never records (or
//! bills) the call twice. A proposal replay's spend is one row of its own
//! (extractor `replay`), so every token the brain spends sums in one ledger:
//! it is written as a reservation of the run's whole budget under the budget
//! lock before any call, and settled to what the run spent afterwards.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgExecutor};
use systemprompt_identifiers::{BrainExtractionId, PipelineVersion};
use systemprompt_traits::RepositoryError;

use super::Pools;
use crate::models::NewExtraction;

#[derive(Debug, Clone)]
pub struct ExtractionRepository {
    pools: Pools,
}

impl ExtractionRepository {
    pub(crate) const fn new(pools: Pools) -> Self {
        Self { pools }
    }

    pub async fn record(
        conn: &mut PgConnection,
        extraction: &NewExtraction,
    ) -> Result<bool, RepositoryError> {
        let record = &extraction.record;
        let id = BrainExtractionId::generate();
        let result = sqlx::query!(
            "INSERT INTO brain_extractions
                 (id, outbox_id, pipeline_version, extractor, kind, model, prompt_version,
                  raw_output, input_tokens, output_tokens, candidates, ai_request_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
             ON CONFLICT (outbox_id, pipeline_version, extractor, kind) DO NOTHING",
            id as _,
            extraction.outbox_id as _,
            extraction.pipeline_version as _,
            record.extractor,
            extraction.kind as _,
            record.model,
            record.prompt_version,
            record.raw_output,
            saturating_i32(record.input_tokens),
            saturating_i32(record.output_tokens),
            saturating_i32(extraction.candidates),
            record.ai_request_id as _,
        )
        .execute(conn)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    #[must_use]
    pub fn day_start(now: DateTime<Utc>) -> DateTime<Utc> {
        now.date_naive()
            .and_hms_opt(0, 0, 0)
            .map_or(now, |midnight| midnight.and_utc())
    }

    pub async fn record_replay_spend(
        executor: impl PgExecutor<'_>,
        version: &PipelineVersion,
        input_tokens: u64,
        output_tokens: u64,
    ) -> Result<BrainExtractionId, RepositoryError> {
        let id = BrainExtractionId::generate();
        sqlx::query!(
            "INSERT INTO brain_extractions
                 (id, outbox_id, pipeline_version, extractor, kind, raw_output,
                  input_tokens, output_tokens)
             VALUES ($1, $1, $2, 'replay', 'replay', '{}'::jsonb, $3, $4)",
            id as _,
            version as _,
            saturating_u64(input_tokens),
            saturating_u64(output_tokens),
        )
        .execute(executor)
        .await?;
        Ok(id)
    }

    pub async fn lock_budget(conn: &mut PgConnection) -> Result<(), RepositoryError> {
        sqlx::query_scalar!(
            r#"SELECT 1 AS "locked!" FROM pg_advisory_xact_lock(hashtext('brain_budget'))"#
        )
        .fetch_one(conn)
        .await?;
        Ok(())
    }

    pub async fn settle_replay_spend(
        executor: impl PgExecutor<'_>,
        id: &BrainExtractionId,
        input_tokens: u64,
        output_tokens: u64,
    ) -> Result<(), RepositoryError> {
        sqlx::query!(
            "UPDATE brain_extractions SET input_tokens = $2, output_tokens = $3 WHERE id = $1",
            id as _,
            saturating_u64(input_tokens),
            saturating_u64(output_tokens),
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn tokens_since(
        executor: impl PgExecutor<'_>,
        since: DateTime<Utc>,
    ) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT COALESCE(SUM(input_tokens + output_tokens), 0)::bigint AS "tokens!"
               FROM brain_extractions WHERE created_at >= $1"#,
            since,
        )
        .fetch_one(executor)
        .await?)
    }

    pub async fn tokens_used_since(&self, since: DateTime<Utc>) -> Result<i64, RepositoryError> {
        Self::tokens_since(&*self.pools.read, since).await
    }
}

pub(super) fn saturating_i32(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

fn saturating_u64(value: u64) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}
