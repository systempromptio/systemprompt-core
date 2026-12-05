//! [`RemoteReleasedReaperJob`]: ends the released `Remote` sessions kept
//! past the profile's retention.
//!
//! A released session keeps its workspace and engine store on the node that
//! ran it until its next message. Every ten minutes each node lists its own
//! released sessions released longer than `released_retention` ago and ends
//! each one `Completed`: a checkout's changes are left as a patch and the
//! directories removed, the path a cancel takes. It then ends, from the
//! database alone, the sessions another node released more than twice the
//! retention ago: that node no longer runs under its name (a restarted pod
//! is named anew), so nothing else would. Each is ended `Failed` with a
//! `RUN_ERROR` naming `remote_state_lost`, and its grants expire.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Instant;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use systemprompt_models::sessions::{REMOTE_STATE_LOST, SessionState};
use systemprompt_provider_contracts::{JobScope, ProviderError, ProviderResult};
use systemprompt_traits::{Job, JobContext, JobResult};

use super::error::RemoteStartError;
use super::handler::RemoteRunHandler;
use super::pump::{record_unrun, run_error};

const BATCH: i64 = 100;
const STATE_LOST: &str = "the node that kept this released session's state is gone";

#[derive(Debug, Clone, Copy, Default)]
pub struct RemoteReleasedReaperJob;

#[async_trait]
impl Job for RemoteReleasedReaperJob {
    fn name(&self) -> &'static str {
        "remote_released_reaper"
    }

    fn description(&self) -> &'static str {
        "Ends the released Remote sessions kept past their retention"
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

fn released_before(retention: chrono::Duration) -> DateTime<Utc> {
    Utc::now().checked_sub_signed(retention).unwrap_or_default()
}

impl RemoteRunHandler {
    pub async fn reap_released(&self) -> Result<(u64, u64), RemoteStartError> {
        let retention = chrono::Duration::from_std(self.parts.config.released_retention)
            .unwrap_or(chrono::Duration::MAX);
        let (ended, failed) = self.reap_own(released_before(retention)).await?;
        let abandoned = retention.checked_mul(2).unwrap_or(chrono::Duration::MAX);
        let (lost, unended) = self.reap_elsewhere(released_before(abandoned)).await?;
        Ok((ended + lost, failed + unended))
    }

    async fn reap_own(&self, before: DateTime<Utc>) -> Result<(u64, u64), RemoteStartError> {
        let config = &self.parts.config;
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

    async fn reap_elsewhere(&self, before: DateTime<Utc>) -> Result<(u64, u64), RemoteStartError> {
        let sessions = &self.parts.sessions;
        let abandoned = sessions
            .list_released_elsewhere_before(&self.parts.config.node_id, before, BATCH)
            .await?;
        let (mut ended, mut failed) = (0, 0);
        for context_id in abandoned {
            match sessions
                .end_released(&context_id, SessionState::Failed)
                .await
            {
                Ok(Some(_)) => {
                    ended += 1;
                    let lost = run_error(STATE_LOST, REMOTE_STATE_LOST);
                    record_unrun(sessions, &context_id, &[], Some(lost)).await;
                },
                Ok(None) => {},
                Err(error) => {
                    failed += 1;
                    tracing::warn!(%context_id, %error, "a released session another node abandoned was not ended");
                },
            }
        }
        Ok((ended, failed))
    }
}
