//! Firing schedules.
//!
//! A schedule fires as its owner through
//! [`RemoteRunHandler::start`](crate::remote::RemoteRunHandler::start), the
//! one way a `Remote` session begins, so a fire is refused for the reasons
//! any start is; a job fire starts with [`SessionGrants::OwnerDecides`].
//! [`ScheduleService::fire_due`] is the fire job's pass: it claims each due
//! schedule by moving its next instant on before starting the session,
//! records what the fire did, and pauses a schedule whose
//! [`MAX_CONSECUTIVE_FAILURES`]th consecutive fire started nothing. Every
//! start first re-checks that the owner may still run the schedule's agent;
//! a fire refused for that pauses the schedule at once with
//! `AgentNotPermitted`. With
//! [`ScheduleNotices`](super::ScheduleNotices) set, every fire that started
//! nothing tells its owner, and the fire that pauses the schedule says so.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_models::sessions::{SchedulePauseReason, StartRemoteSessionResponse};

use super::convert::{next_fire_of, reason_str, start_request};
use super::error::{ScheduleError, ScheduleResult};
use super::notify::{FailedFire, FailureNotice};
use super::rows::{FireRecord, ScheduleRow};
use super::service::ScheduleService;
use crate::remote::{RemoteStartError, SessionGrants, StartOrigin};

pub const MAX_CONSECUTIVE_FAILURES: i32 = 3;

/// What one pass of the fire job did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FirePass {
    pub fired: u64,
    pub failed: u64,
}

impl ScheduleService {
    pub(super) async fn start(
        &self,
        row: &ScheduleRow,
        grants: SessionGrants,
    ) -> ScheduleResult<StartRemoteSessionResponse> {
        self.admit_agent(&row.user_id, &row.agent_name).await?;
        let handler = self
            .remote
            .as_ref()
            .ok_or(RemoteStartError::RuntimeUnavailable)?;
        let origin = StartOrigin::Schedule(row.id.clone());
        Ok(handler
            .start(&row.user_id, start_request(row)?, grants, origin)
            .await?)
    }

    pub async fn fire_due(&self, now: DateTime<Utc>, limit: i64) -> ScheduleResult<FirePass> {
        let mut pass = FirePass::default();
        for row in self.repo.list_due_schedules(now, limit).await? {
            let Some(due) = row.next_fire_at else {
                continue;
            };
            let following = match next_fire_of(row.cron.as_deref(), row.time_zone.as_deref(), now) {
                Ok(next) => next,
                Err(error) => {
                    tracing::warn!(schedule = %row.id, %error, "a stored cadence no longer fires");
                    None
                },
            };
            if !self
                .repo
                .update_claimed_fire(&row.id, due, following)
                .await?
            {
                continue;
            }
            let fire = self.fire(&row, now, &mut pass).await;
            self.repo.update_fired(&row.id, fire).await?;
        }
        Ok(pass)
    }

    async fn fire(
        &self,
        row: &ScheduleRow,
        now: DateTime<Utc>,
        pass: &mut FirePass,
    ) -> FireRecord<'static> {
        match self.start(row, SessionGrants::OwnerDecides).await {
            Ok(started) => {
                tracing::info!(schedule = %row.id, context_id = %started.context_id, "a schedule fired");
                pass.fired += 1;
                FireRecord {
                    fired_at: now,
                    failures: 0,
                    pause_reason: None,
                }
            },
            Err(error) => self.failed(row, now, pass, &error).await,
        }
    }

    async fn failed(
        &self,
        row: &ScheduleRow,
        now: DateTime<Utc>,
        pass: &mut FirePass,
        error: &ScheduleError,
    ) -> FireRecord<'static> {
        let failures = row.failures.saturating_add(1);
        tracing::warn!(schedule = %row.id, %error, failures, "a schedule's fire started nothing");
        pass.failed += 1;
        let refused = matches!(error, ScheduleError::AgentNotPermitted(_));
        let (fire, pause_reason) = if refused {
            (
                FailedFire::NotPermitted,
                Some(SchedulePauseReason::AgentNotPermitted),
            )
        } else if failures >= MAX_CONSECUTIVE_FAILURES {
            (
                FailedFire::Paused { failures },
                Some(SchedulePauseReason::RepeatedFailure),
            )
        } else {
            (FailedFire::Failed { failures }, None)
        };
        if let Some(notices) = &self.notices {
            notices
                .failed(
                    &self.repo,
                    row,
                    FailureNotice {
                        fire,
                        reason: &error.to_string(),
                        at: now,
                    },
                )
                .await;
        }
        FireRecord {
            fired_at: now,
            failures,
            pause_reason: pause_reason.map(reason_str),
        }
    }
}
