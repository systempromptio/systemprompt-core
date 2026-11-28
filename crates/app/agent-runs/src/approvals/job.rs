//! [`ApprovalTimeoutJob`]: every minute, held calls past their time are
//! marked `expired` and denied.
//!
//! A held call's time is `expires_at` on its approval row, set when the
//! enforcement point opens it from the `require_approval` policy's
//! `expiry_seconds` (`ApprovalSettings` in the governance config, 900
//! seconds, fifteen minutes, by default). Each expired call's session gets
//! the `approval_decided` event with `TimedOut` and its device or runtime
//! the timed-out decision.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::{Duration, Instant};

use async_trait::async_trait;
use systemprompt_provider_contracts::{JobScope, ProviderError, ProviderResult};
use systemprompt_traits::{Job, JobContext, JobResult};

use super::service::ApprovalService;

const BATCH: i64 = 200;
const BUDGET: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, Default)]
pub struct ApprovalTimeoutJob;

#[async_trait]
impl Job for ApprovalTimeoutJob {
    fn name(&self) -> &'static str {
        "session_approval_timeout"
    }

    fn description(&self) -> &'static str {
        "Denies held calls no one answered before they expired, and tells their sessions"
    }

    fn schedule(&self) -> &'static str {
        "0 * * * * *"
    }

    fn scope(&self) -> JobScope {
        JobScope::Cluster
    }

    async fn execute(&self, ctx: &JobContext) -> ProviderResult<JobResult> {
        let started = Instant::now();
        let approvals = ctx.get::<ApprovalService>()?;
        let mut expired = 0u64;
        while started.elapsed() < BUDGET {
            let marked = approvals
                .expire_due(BATCH)
                .await
                .map_err(|e| ProviderError::Internal(Box::new(e)))?;
            expired += u64::try_from(marked).unwrap_or(u64::MAX);
            if i64::try_from(marked).unwrap_or(i64::MAX) < BATCH {
                break;
            }
        }
        if expired > 0 {
            tracing::info!(expired, "held calls past their time were denied");
        }
        Ok(JobResult::success()
            .with_stats(expired, 0)
            .with_duration(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)))
    }
}
