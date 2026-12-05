//! [`RemoteReleasedReaperJob`]: ends the released `Remote` sessions this
//! node has kept past the profile's retention.
//!
//! A released session keeps its workspace and engine store on the node that
//! ran it until its next message. Every ten minutes each node lists its own
//! released sessions untouched for longer than `released_retention` and ends
//! each one `Completed`: a checkout's changes are left as a patch and the
//! directories removed, the path a cancel takes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Instant;

use async_trait::async_trait;
use chrono::Utc;
use systemprompt_models::sessions::SessionState;
use systemprompt_provider_contracts::{JobScope, ProviderError, ProviderResult};
use systemprompt_traits::{Job, JobContext, JobResult};

use super::error::RemoteStartError;
use super::handler::RemoteRunHandler;

const BATCH: i64 = 100;

#[derive(Debug, Clone, Copy, Default)]
pub struct RemoteReleasedReaperJob;

#[async_trait]
impl Job for RemoteReleasedReaperJob {
    fn name(&self) -> &'static str {
        "remote_released_reaper"
    }

    fn description(&self) -> &'static str {
        "Ends the released Remote sessions this node has kept past their retention"
    }

    fn schedule(&self) -> &'static str {
        "0 */10 * * * *"
    }

    fn scope(&self) -> JobScope {
        JobScope::Node
    }

    async fn execute(&self, ctx: &JobContext) -> ProviderResult<JobResult> {
        let started = Instant::now();
        let handler = ctx.get::<RemoteRunHandler>()?;
        let (ended, failed) = handler
            .reap_released()
            .await
            .map_err(|e| ProviderError::Internal(Box::new(e)))?;
        Ok(JobResult::success()
            .with_stats(ended, failed)
            .with_duration(u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)))
    }
}

impl RemoteRunHandler {
    pub async fn reap_released(&self) -> Result<(u64, u64), RemoteStartError> {
        let config = &self.parts.config;
        let retention =
            chrono::Duration::from_std(config.released_retention).unwrap_or(chrono::Duration::MAX);
        let before = Utc::now().checked_sub_signed(retention).unwrap_or_default();
        let released = self
            .parts
            .sessions
            .list_released_before(&config.node_id, before, BATCH)
            .await?;
        let (mut ended, mut failed) = (0, 0);
        for (context_id, _owner) in released {
            match self
                .end_released(&context_id, SessionState::Completed)
                .await
            {
                Ok(true) => ended += 1,
                Ok(false) => {},
                Err(error) => {
                    failed += 1;
                    tracing::warn!(%context_id, %error, "a released session past its retention was not ended");
                },
            }
        }
        Ok((ended, failed))
    }
}
