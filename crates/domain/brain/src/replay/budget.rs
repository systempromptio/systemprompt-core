//! [`CountingModel`]: wraps the model client a dry run uses, counts the
//! tokens its calls spend and refuses every call once the run's share of
//! the daily extraction budget is spent.
//!
//! `remaining_budget` reads what is left of the daily budget from the token
//! ledger and refuses a run when nothing is; `record_spend` writes a run's
//! spend to that ledger after its transaction is rolled back.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::Utc;
use sqlx::PgPool;
use systemprompt_extension::brain::{BrainModelClient, BrainModelError};
use systemprompt_identifiers::PipelineVersion;
use systemprompt_manifest::profile::BrainProfile;
use systemprompt_models::brain::{BrainModelRequest, BrainModelResponse};

use crate::error::{BrainError, BrainResult};
use crate::repository::ExtractionRepository;

pub struct CountingModel {
    inner: Arc<dyn BrainModelClient>,
    budget: u64,
    input: AtomicU64,
    output: AtomicU64,
}

impl std::fmt::Debug for CountingModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CountingModel")
            .field("budget", &self.budget)
            .field("spent", &self.spent())
            .finish_non_exhaustive()
    }
}

impl CountingModel {
    #[must_use]
    pub const fn new(inner: Arc<dyn BrainModelClient>, budget: u64) -> Self {
        Self {
            inner,
            budget,
            input: AtomicU64::new(0),
            output: AtomicU64::new(0),
        }
    }

    #[must_use]
    pub fn input_tokens(&self) -> u64 {
        self.input.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn output_tokens(&self) -> u64 {
        self.output.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn spent(&self) -> u64 {
        self.input_tokens().saturating_add(self.output_tokens())
    }

    #[must_use]
    pub fn exhausted(&self) -> bool {
        self.spent() >= self.budget
    }
}

#[async_trait::async_trait]
impl BrainModelClient for CountingModel {
    async fn complete(
        &self,
        request: BrainModelRequest,
    ) -> Result<BrainModelResponse, BrainModelError> {
        if self.exhausted() {
            return Err(BrainModelError::Refused {
                reason: "the replay token budget is spent".to_owned(),
            });
        }
        let response = self.inner.complete(request).await?;
        self.input
            .fetch_add(u64::from(response.input_tokens), Ordering::Relaxed);
        self.output
            .fetch_add(u64::from(response.output_tokens), Ordering::Relaxed);
        Ok(response)
    }
}

pub(super) async fn remaining_budget(pool: &PgPool, profile: &BrainProfile) -> BrainResult<u64> {
    let day_start = ExtractionRepository::day_start(Utc::now());
    let used = ExtractionRepository::tokens_since(pool, day_start).await?;
    let remaining = profile
        .extraction
        .daily_token_budget
        .saturating_sub(u64::try_from(used).unwrap_or(0));
    if remaining == 0 {
        return Err(BrainError::BudgetExhausted);
    }
    Ok(remaining)
}

pub(super) async fn record_spend(
    pool: &PgPool,
    counting: &CountingModel,
    version: &PipelineVersion,
) -> BrainResult<()> {
    if counting.spent() == 0 {
        return Ok(());
    }
    ExtractionRepository::record_replay_spend(
        pool,
        version,
        counting.input_tokens(),
        counting.output_tokens(),
    )
    .await?;
    Ok(())
}
