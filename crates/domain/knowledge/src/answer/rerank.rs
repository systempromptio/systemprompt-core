//! Reranking: a cross-encoder in front of the fused order, failing open.
//!
//! [`Reranker`] is the port (Cohere in dynbrain). Core's AI service has no
//! rerank call, so [`UnavailableReranker`] is the default and every list keeps
//! its fused order with the reason `no_provider`. [`rerank_hits`] reorders the
//! hits by the provider's scores and always returns a [`ScoringTrace`] naming
//! which scoring the scores came from. [`RerankBreaker`] writes a provider off
//! after a failure on the wire: 60 s, doubling with each failure in a row up to
//! 900 s; a request the provider answered and refused does not open it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::Serialize;

use crate::ingest::embed::FailureCause;
use crate::search::service::Hit;

pub const COOLDOWN: Duration = Duration::from_mins(1);
pub const MAX_COOLDOWN: Duration = Duration::from_mins(15);

/// Why a rerank call failed.
#[derive(Debug, Clone, thiserror::Error)]
pub enum RerankFailure {
    #[error("no reranking model is offered here")]
    NotOffered,
    #[error("the reranker could not be reached")]
    Unreachable(#[source] FailureCause),
    #[error("the reranker answered with status {0}")]
    Status(u16),
    #[error("the reranker did not answer within {0:?}")]
    TimedOut(Duration),
}

impl RerankFailure {
    pub fn opens_breaker(&self) -> bool {
        match self {
            Self::NotOffered => false,
            Self::Status(code) => !(400..500).contains(code) || matches!(code, 404 | 410 | 429),
            Self::Unreachable(_) | Self::TimedOut(_) => true,
        }
    }
}

/// A cross-encoder scoring documents against a query; held as `Arc<dyn
/// Reranker>`, hence `#[async_trait]`.
#[async_trait]
pub trait Reranker: Send + Sync + std::fmt::Debug {
    fn provider(&self) -> &str;

    fn endpoint(&self) -> &str;

    async fn rerank(
        &self,
        query: &str,
        documents: &[String],
    ) -> Result<Vec<(usize, f64)>, RerankFailure>;
}

/// The reranker of an instance whose AI service offers none.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnavailableReranker;

#[async_trait]
impl Reranker for UnavailableReranker {
    fn provider(&self) -> &'static str {
        "none"
    }

    fn endpoint(&self) -> &'static str {
        ""
    }

    async fn rerank(
        &self,
        _query: &str,
        _documents: &[String],
    ) -> Result<Vec<(usize, f64)>, RerankFailure> {
        Err(RerankFailure::NotOffered)
    }
}

/// Which scoring produced the scores of a result list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoreSource {
    Fusion,
    CrossEncoder,
}

/// Why a result list kept the fused order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FusionReason {
    NotRequested,
    NoHits,
    NoProvider,
    BreakerOpen,
    Error,
    EmptyResponse,
}

/// What scored a result list, and why when it was not the reranker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScoringTrace {
    pub scoring: ScoreSource,
    pub provider: Option<String>,
    pub reason: Option<FusionReason>,
}

impl ScoringTrace {
    pub const fn fused(reason: FusionReason) -> Self {
        Self {
            scoring: ScoreSource::Fusion,
            provider: None,
            reason: Some(reason),
        }
    }

    fn fused_by(provider: &str, reason: FusionReason) -> Self {
        Self {
            scoring: ScoreSource::Fusion,
            provider: Some(provider.to_owned()),
            reason: Some(reason),
        }
    }
}

/// The reranking providers written off, by provider and endpoint.
#[derive(Debug, Default)]
pub struct RerankBreaker {
    open: Mutex<HashMap<(String, String), (u32, Instant)>>,
}

impl RerankBreaker {
    pub fn remaining(&self, provider: &str, endpoint: &str, now: Instant) -> Duration {
        let key = (provider.to_owned(), endpoint.to_owned());
        let until = self
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .map(|(_, until)| *until);
        until.map_or(Duration::ZERO, |until| until.saturating_duration_since(now))
    }

    pub fn fail(&self, provider: &str, endpoint: &str, now: Instant) -> Duration {
        let key = (provider.to_owned(), endpoint.to_owned());
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let failures = open.get(&key).map_or(0, |(failures, _)| *failures) + 1;
        let wait = cooldown(failures);
        open.insert(key, (failures, now + wait));
        drop(open);
        wait
    }

    pub fn succeed(&self, provider: &str, endpoint: &str) {
        let key = (provider.to_owned(), endpoint.to_owned());
        self.open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&key);
    }
}

pub fn cooldown(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(10);
    COOLDOWN.saturating_mul(1 << doublings).min(MAX_COOLDOWN)
}

pub async fn rerank_hits(
    reranker: Option<&dyn Reranker>,
    breaker: &RerankBreaker,
    query: &str,
    hits: Vec<Hit>,
) -> (Vec<Hit>, ScoringTrace) {
    if hits.is_empty() {
        return (hits, ScoringTrace::fused(FusionReason::NoHits));
    }
    let Some(reranker) = reranker else {
        return (hits, ScoringTrace::fused(FusionReason::NoProvider));
    };
    let (provider, endpoint) = (reranker.provider(), reranker.endpoint());
    if !breaker
        .remaining(provider, endpoint, Instant::now())
        .is_zero()
    {
        return (
            hits,
            ScoringTrace::fused_by(provider, FusionReason::BreakerOpen),
        );
    }
    let documents: Vec<String> = hits.iter().map(|hit| hit.passage.content.clone()).collect();
    let ordered = match reranker.rerank(query, &documents).await {
        Ok(ordered) => ordered,
        Err(RerankFailure::NotOffered) => {
            return (hits, ScoringTrace::fused(FusionReason::NoProvider));
        },
        Err(failure) => {
            if failure.opens_breaker() {
                let wait = breaker.fail(provider, endpoint, Instant::now());
                tracing::warn!(provider, error = %failure, wait_secs = wait.as_secs(), "knowledge rerank failed on the wire; keeping the fused order");
            } else {
                tracing::error!(provider, error = %failure, "knowledge rerank was refused; keeping the fused order");
            }
            return (hits, ScoringTrace::fused_by(provider, FusionReason::Error));
        },
    };
    breaker.succeed(provider, endpoint);
    let scored: Vec<Hit> = ordered
        .into_iter()
        .filter_map(|(index, score)| {
            hits.get(index).map(|hit| Hit {
                score,
                ..hit.clone()
            })
        })
        .collect();
    if scored.is_empty() {
        return (
            hits,
            ScoringTrace::fused_by(provider, FusionReason::EmptyResponse),
        );
    }
    let trace = ScoringTrace {
        scoring: ScoreSource::CrossEncoder,
        provider: Some(provider.to_owned()),
        reason: None,
    };
    (scored, trace)
}
