//! [`ScheduleService`]: an owner's schedules, and firing them.
//!
//! A schedule fires as its owner through [`RemoteRunHandler::start`], the
//! one way a `Remote` session begins, so a fire is refused for the reasons
//! any start is; a job fire starts with [`SessionGrants::OwnerDecides`].
//! [`ScheduleService::fire_due`] is the fire job's pass: it claims each due
//! schedule by moving its next instant on before starting the session,
//! records what the fire did, and pauses a schedule whose
//! [`MAX_CONSECUTIVE_FAILURES`]th consecutive fire started nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{ScheduledJobId, UserId};
use systemprompt_models::api::KeysetCursor;
use systemprompt_models::sessions::{
    CreateScheduleRequest, ScheduleDetail, ScheduleListQuery, SchedulePage, SchedulePauseReason,
    ScheduleSummary, StartRemoteSessionResponse, UpdateScheduleRequest,
};

use super::convert::{detail_of, next_fire, reason_str, start_request, summary_of, vet};
use super::error::{ScheduleError, ScheduleResult};
use super::repository::ScheduleRepository;
use super::rows::{FireRecord, ScheduleDefinition, ScheduleRow};
use crate::remote::{RemoteRunHandler, RemoteStartError, SessionGrants, StartOrigin};

const DEFAULT_LIST_LIMIT: u32 = 50;
const MAX_LIST_LIMIT: u32 = 200;
pub const MAX_CONSECUTIVE_FAILURES: i32 = 3;

/// What one pass of the fire job did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FirePass {
    pub fired: u64,
    pub failed: u64,
}

#[derive(Debug, Clone)]
pub struct ScheduleService {
    repo: ScheduleRepository,
    remote: Option<RemoteRunHandler>,
}

fn found(id: &ScheduledJobId, changed: bool) -> ScheduleResult<()> {
    changed
        .then_some(())
        .ok_or_else(|| ScheduleError::NotFound(id.clone()))
}

impl ScheduleService {
    #[must_use]
    pub const fn new(repo: ScheduleRepository, remote: Option<RemoteRunHandler>) -> Self {
        Self { repo, remote }
    }

    async fn owned(&self, owner: &UserId, id: &ScheduledJobId) -> ScheduleResult<ScheduleRow> {
        self.repo
            .find_owned_schedule(id, owner)
            .await?
            .ok_or_else(|| ScheduleError::NotFound(id.clone()))
    }

    pub async fn create(
        &self,
        owner: &UserId,
        request: &CreateScheduleRequest,
    ) -> ScheduleResult<ScheduleSummary> {
        vet(request)?;
        let id = ScheduledJobId::generate();
        let workspace = serde_json::to_value(&request.workspace)?;
        let cron = request.cadence.cron.trim();
        self.repo
            .insert_schedule(
                &id,
                owner,
                ScheduleDefinition {
                    name: request.name.trim(),
                    agent: &request.agent,
                    prompt: &request.prompt,
                    workspace: &workspace,
                    cron,
                    next_fire_at: Some(next_fire(cron, Utc::now())?),
                },
            )
            .await?;
        self.get(owner, &id).await
    }

    pub async fn list(
        &self,
        owner: &UserId,
        query: &ScheduleListQuery,
    ) -> ScheduleResult<SchedulePage> {
        let limit = query
            .limit
            .unwrap_or(DEFAULT_LIST_LIMIT)
            .clamp(1, MAX_LIST_LIMIT);
        let after = query
            .cursor
            .as_deref()
            .map(|raw| {
                raw.parse::<KeysetCursor<String>>()
                    .map_err(ScheduleError::MalformedCursor)
            })
            .transpose()?;
        let mut rows = self
            .repo
            .list_owned_schedules(
                owner,
                after.as_ref().map(|cursor| (cursor.at, cursor.id.as_str())),
                i64::from(limit) + 1,
            )
            .await?;
        let page = usize::try_from(limit).unwrap_or(usize::MAX);
        let more = rows.len() > page;
        rows.truncate(page);
        let next_cursor = if more {
            rows.last().map(|row| {
                KeysetCursor::new(row.created_at, row.id.as_str().to_owned()).to_string()
            })
        } else {
            None
        };
        let schedules = rows
            .into_iter()
            .map(summary_of)
            .collect::<ScheduleResult<Vec<_>>>()?;
        Ok(SchedulePage {
            schedules,
            next_cursor,
        })
    }

    pub async fn get(
        &self,
        owner: &UserId,
        id: &ScheduledJobId,
    ) -> ScheduleResult<ScheduleSummary> {
        summary_of(self.owned(owner, id).await?)
    }

    pub async fn detail(
        &self,
        owner: &UserId,
        id: &ScheduledJobId,
    ) -> ScheduleResult<ScheduleDetail> {
        detail_of(self.owned(owner, id).await?)
    }

    pub async fn set_paused(
        &self,
        owner: &UserId,
        id: &ScheduledJobId,
        paused: bool,
    ) -> ScheduleResult<ScheduleSummary> {
        let row = self.owned(owner, id).await?;
        let (reason, next_fire_at) = if paused {
            (Some(reason_str(SchedulePauseReason::ByOwner)), None)
        } else {
            (None, Some(next_fire(&row.cron, Utc::now())?))
        };
        let changed = self
            .repo
            .update_paused(id, owner, reason, next_fire_at)
            .await?;
        found(id, changed)?;
        self.get(owner, id).await
    }

    pub async fn update(
        &self,
        owner: &UserId,
        id: &ScheduledJobId,
        request: &UpdateScheduleRequest,
    ) -> ScheduleResult<ScheduleSummary> {
        vet(request)?;
        let row = self.owned(owner, id).await?;
        let workspace = serde_json::to_value(&request.workspace)?;
        let cron = request.cadence.cron.trim();
        let next_fire_at = if row.pause_reason.is_some() {
            None
        } else {
            Some(next_fire(cron, Utc::now())?)
        };
        let changed = self
            .repo
            .update_definition(
                id,
                owner,
                ScheduleDefinition {
                    name: request.name.trim(),
                    agent: &request.agent,
                    prompt: &request.prompt,
                    workspace: &workspace,
                    cron,
                    next_fire_at,
                },
            )
            .await?;
        found(id, changed)?;
        self.get(owner, id).await
    }

    pub async fn delete(&self, owner: &UserId, id: &ScheduledJobId) -> ScheduleResult<()> {
        found(id, self.repo.delete_schedule(id, owner).await?)
    }

    pub async fn run_now(
        &self,
        owner: &UserId,
        id: &ScheduledJobId,
        grants: SessionGrants,
    ) -> ScheduleResult<StartRemoteSessionResponse> {
        let row = self.owned(owner, id).await?;
        let started = self.start(&row, grants).await?;
        self.repo
            .update_fired(
                id,
                FireRecord {
                    fired_at: Utc::now(),
                    failures: 0,
                    pause_reason: row.pause_reason.as_deref(),
                },
            )
            .await?;
        Ok(started)
    }

    async fn start(
        &self,
        row: &ScheduleRow,
        grants: SessionGrants,
    ) -> ScheduleResult<StartRemoteSessionResponse> {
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
            let following = match next_fire(&row.cron, now) {
                Ok(next) => Some(next),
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
            Err(error) => {
                let failures = row.failures.saturating_add(1);
                tracing::warn!(schedule = %row.id, %error, failures, "a schedule's fire started nothing");
                pass.failed += 1;
                FireRecord {
                    fired_at: now,
                    failures,
                    pause_reason: (failures >= MAX_CONSECUTIVE_FAILURES)
                        .then_some(reason_str(SchedulePauseReason::RepeatedFailure)),
                }
            },
        }
    }
}
