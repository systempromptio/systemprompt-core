//! [`ScheduleService`]: an owner's schedules; firing them is in `fire`.
//!
//! Create, edit and every start check the agent through [`ScheduleAgents`]:
//! an agent the registry does not hold enabled, or one the owner may not
//! run, is refused. The registry is a constructor argument: a service never
//! exists without one. Create and edit trim the schedule's model and refuse
//! one that is blank or overlong, as a start does.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use systemprompt_identifiers::{AgentName, ModelId, ScheduledJobId, UserId};
use systemprompt_models::api::KeysetCursor;
use systemprompt_models::sessions::{
    CreateScheduleRequest, ScheduleDetail, ScheduleListQuery, SchedulePage, SchedulePauseReason,
    ScheduleSummary, StartRemoteSessionResponse, UpdateScheduleRequest,
};

use super::agents::ScheduleAgents;
use super::convert::{detail_of, next_fire_of, reason_str, summary_of, vet};
use super::error::{ScheduleError, ScheduleResult};
use super::notify::ScheduleNotices;
use super::repository::ScheduleRepository;
use super::rows::{FireRecord, ScheduleDefinition, ScheduleRow};
use crate::remote::{RemoteRunHandler, SessionGrants, vet_model};

const DEFAULT_LIST_LIMIT: u32 = 50;
const MAX_LIST_LIMIT: u32 = 200;

#[derive(Debug, Clone)]
pub struct ScheduleService {
    pub(super) repo: ScheduleRepository,
    pub(super) remote: Option<RemoteRunHandler>,
    agents: ScheduleAgents,
    pub(super) notices: Option<ScheduleNotices>,
}

fn found(id: &ScheduledJobId, changed: bool) -> ScheduleResult<()> {
    changed
        .then_some(())
        .ok_or_else(|| ScheduleError::NotFound(id.clone()))
}

impl ScheduleService {
    #[must_use]
    pub const fn new(
        repo: ScheduleRepository,
        remote: Option<RemoteRunHandler>,
        agents: ScheduleAgents,
    ) -> Self {
        Self {
            repo,
            remote,
            agents,
            notices: None,
        }
    }

    #[must_use]
    pub fn notifying(mut self, notices: ScheduleNotices) -> Self {
        self.notices = Some(notices);
        self
    }

    pub(super) async fn admit_agent(
        &self,
        owner: &UserId,
        agent: &AgentName,
    ) -> ScheduleResult<()> {
        self.agents.admit(owner, agent).await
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
        let model = vet_model(request.model.clone())?;
        self.admit_agent(owner, &request.agent).await?;
        let id = ScheduledJobId::generate();
        let workspace = serde_json::to_value(&request.workspace)?;
        let cron = request.cadence.as_ref().map(|cadence| cadence.cron.trim());
        let time_zone = request
            .cadence
            .as_ref()
            .and_then(|cadence| cadence.time_zone.as_deref());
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
                    time_zone,
                    model: model.as_ref().map(ModelId::as_str),
                    next_fire_at: next_fire_of(cron, time_zone, Utc::now())?,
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
            (
                None,
                next_fire_of(row.cron.as_deref(), row.time_zone.as_deref(), Utc::now())?,
            )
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
        let model = vet_model(request.model.clone())?;
        let row = self.owned(owner, id).await?;
        self.admit_agent(owner, &request.agent).await?;
        let workspace = serde_json::to_value(&request.workspace)?;
        let cron = request.cadence.as_ref().map(|cadence| cadence.cron.trim());
        let time_zone = request
            .cadence
            .as_ref()
            .and_then(|cadence| cadence.time_zone.as_deref());
        let next_fire_at = if row.pause_reason.is_some() {
            None
        } else {
            next_fire_of(cron, time_zone, Utc::now())?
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
                    time_zone,
                    model: model.as_ref().map(ModelId::as_str),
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
}
