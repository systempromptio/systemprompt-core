//! [`CountingModel`]: wraps the model client a dry run uses, counts the
//! tokens its calls spend and refuses every call once the run's share of
//! the daily extraction budget is spent.
//!
//! `reserve_budget` takes the budget lock, reads what is left of the daily
//! budget from the token ledger, refuses a run when nothing is, and records
//! the run's share as a reservation in the same transaction, so concurrent
//! runs never draw the same tokens. `settle_spend` rewrites the reservation
//! to what the run spent; a run that never settles (its rollback failed or
//! its request was cancelled) leaves the whole reservation counted, never
//! less than it spent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::Utc;
use sqlx::PgPool;
use systemprompt_extension::brain::{BrainModelClient, BrainModelError};
use systemprompt_identifiers::{BrainExtractionId, PipelineVersion};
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

pub(super) struct Reservation {
    pub(super) id: BrainExtractionId,
    pub(super) budget: u64,
}

pub(super) async fn reserve_budget(
    pool: &PgPool,
    profile: &BrainProfile,
    share: u64,
    version: &PipelineVersion,
) -> BrainResult<Reservation> {
    let mut tx = pool.begin().await?;
    ExtractionRepository::lock_budget(&mut tx).await?;
    let day_start = ExtractionRepository::day_start(Utc::now());
    let used = ExtractionRepository::tokens_since(&mut *tx, day_start).await?;
    let daily = profile.extraction.daily_token_budget;
    let remaining = daily.saturating_sub(u64::try_from(used).unwrap_or(0));
    if remaining == 0 {
        return Err(BrainError::BudgetExhausted);
    }
    let budget = (daily / share).min(remaining);
    let id = ExtractionRepository::record_replay_spend(&mut *tx, version, budget, 0).await?;
    tx.commit().await?;
    Ok(Reservation { id, budget })
}

pub(super) async fn settle_spend(
    pool: &PgPool,
    reservation: &Reservation,
    counting: &CountingModel,
) -> BrainResult<()> {
    ExtractionRepository::settle_replay_spend(
        pool,
        &reservation.id,
        counting.input_tokens(),
        counting.output_tokens(),
    )
    .await?;
    Ok(())
}
