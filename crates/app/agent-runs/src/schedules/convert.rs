//! What the schedule service checks and derives without the store: a
//! request it will take, the next instant of a cadence, and the wire forms
//! of a stored row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::str::FromStr;

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use systemprompt_identifiers::{MessageId, ModelId};
use systemprompt_models::sessions::{
    CreateScheduleRequest, ScheduleCadence, ScheduleDetail, SchedulePauseReason, ScheduleState,
    ScheduleSummary, StartRemoteSessionRequest,
};

use super::cadence::Cadence;
use super::error::{MAX_SCHEDULE_NAME_LEN, ScheduleError, ScheduleResult};
use super::rows::ScheduleRow;

pub(super) const fn reason_str(reason: SchedulePauseReason) -> &'static str {
    match reason {
        SchedulePauseReason::ByOwner => "by_owner",
        SchedulePauseReason::RepeatedFailure => "repeated_failure",
        SchedulePauseReason::AgentNotPermitted => "agent_not_permitted",
    }
}

fn reason_of(stored: &str) -> ScheduleResult<SchedulePauseReason> {
    [
        SchedulePauseReason::ByOwner,
        SchedulePauseReason::RepeatedFailure,
        SchedulePauseReason::AgentNotPermitted,
    ]
    .into_iter()
    .find(|reason| reason_str(*reason) == stored)
    .ok_or_else(|| ScheduleError::Corrupt {
        column: "pause_reason",
        value: stored.to_owned(),
    })
}

fn zone_of(time_zone: Option<&str>) -> ScheduleResult<Tz> {
    time_zone.map_or(Ok(Tz::UTC), |name| {
        Tz::from_str(name).map_err(|source| ScheduleError::InvalidTimeZone {
            zone: name.to_owned(),
            source,
        })
    })
}

pub(super) fn cadence_of(cron: &str, time_zone: Option<&str>) -> ScheduleResult<Cadence> {
    let zone = zone_of(time_zone)?;
    Cadence::parse(cron)
        .map(|cadence| cadence.in_zone(zone))
        .map_err(|source| ScheduleError::InvalidCadence {
            cron: cron.to_owned(),
            source,
        })
}

fn next_fire(
    cron: &str,
    time_zone: Option<&str>,
    after: DateTime<Utc>,
) -> ScheduleResult<DateTime<Utc>> {
    cadence_of(cron, time_zone)?
        .next_after(after)
        .map_err(|source| ScheduleError::InvalidCadence {
            cron: cron.to_owned(),
            source,
        })
}

pub(super) fn next_fire_of(
    cron: Option<&str>,
    time_zone: Option<&str>,
    after: DateTime<Utc>,
) -> ScheduleResult<Option<DateTime<Utc>>> {
    cron.map(|cron| next_fire(cron, time_zone, after))
        .transpose()
}

pub(super) fn vet(request: &CreateScheduleRequest) -> ScheduleResult<()> {
    let name = request.name.trim();
    if name.is_empty() || name.chars().count() > MAX_SCHEDULE_NAME_LEN {
        return Err(ScheduleError::InvalidName);
    }
    if request.prompt.trim().is_empty() {
        return Err(ScheduleError::EmptyPrompt);
    }
    request.cadence.as_ref().map_or(Ok(()), |cadence| {
        cadence_of(&cadence.cron, cadence.time_zone.as_deref()).map(drop)
    })
}

pub(super) fn summary_of(row: ScheduleRow) -> ScheduleResult<ScheduleSummary> {
    let state = match row.pause_reason.as_deref() {
        None => ScheduleState::Active,
        Some(stored) => ScheduleState::Paused {
            reason: reason_of(stored)?,
        },
    };
    Ok(ScheduleSummary {
        id: row.id,
        name: row.name,
        agent: row.agent_name,
        workspace: serde_json::from_value(row.workspace)?,
        cadence: row.cron.map(|cron| ScheduleCadence {
            cron,
            time_zone: row.time_zone,
        }),
        model: row.model.map(ModelId::new),
        state,
        next_fire_at: row.next_fire_at,
        last_fired_at: row.last_fired_at,
        consecutive_failures: u32::try_from(row.failures).unwrap_or(0),
        created_at: row.created_at,
    })
}

pub(super) fn detail_of(row: ScheduleRow) -> ScheduleResult<ScheduleDetail> {
    let prompt = row.prompt.clone();
    Ok(ScheduleDetail {
        summary: summary_of(row)?,
        prompt,
    })
}

pub(super) fn start_request(row: &ScheduleRow) -> ScheduleResult<StartRemoteSessionRequest> {
    Ok(StartRemoteSessionRequest {
        model: row.model.clone().map(ModelId::new),
        effort: None,
        approval: None,
        message_id: MessageId::generate(),
        agent: Some(row.agent_name.clone()),
        resume_agent: None,
        prompt: row.prompt.clone(),
        workspace: serde_json::from_value(row.workspace.clone())?,
        context: Vec::new(),
        activate: Vec::new(),
    })
}
