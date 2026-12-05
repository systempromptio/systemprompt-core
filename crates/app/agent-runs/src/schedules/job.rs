//! [`SessionScheduleJob`]: every minute, each schedule whose next instant has
//! passed starts its `Remote` session.
//!
//! One node of the cluster runs a pass. A schedule the pass does not reach
//! within its batch is still due on the next pass, a minute later. A host
//! that withholds the schedule service runs no pass.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Instant;

use async_trait::async_trait;
use chrono::Utc;
use systemprompt_provider_contracts::{JobScope, ProviderError, ProviderResult};
use systemprompt_traits::{Job, JobContext, JobResult};

use super::service::ScheduleService;

const BATCH: i64 = 50;

#[derive(Debug, Clone, Copy, Default)]
pub struct SessionScheduleJob;

#[async_trait]
impl Job for SessionScheduleJob {
    fn name(&self) -> &'static str {
        "session_schedule_fire"
    }

    fn description(&self) -> &'static str {
        "Starts the Remote session of each schedule whose cadence has come due"
    }

    fn schedule(&self) -> &'static str {
        "0 * * * * *"
    }

    fn scope(&self) -> JobScope {
        JobScope::Cluster
    }

    async fn execute(&self, ctx: &JobContext) -> ProviderResult<JobResult> {
        let started = Instant::now();
        let Some(schedules) = ctx.find::<ScheduleService>() else {
            tracing::debug!(
                job = self.name(),
                "no schedule service on this host; no schedule fires"
            );
            return Ok(JobResult::success().with_stats(0, 0));
        };
        let pass = schedules
            .fire_due(Utc::now(), BATCH)
            .await
            .map_err(|e| ProviderError::Internal(Box::new(e)))?;
        Ok(JobResult::success()
            .with_stats(pass.fired, pass.failed)
            .with_duration(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)))
    }
}
