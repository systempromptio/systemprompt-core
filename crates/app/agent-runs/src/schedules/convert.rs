//! What the schedule service checks and derives without the store: a
//! request it will take, the next instant of a cadence, and the wire forms
//! of a stored row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::MessageId;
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

pub(super) fn cadence_of(cron: &str) -> ScheduleResult<Cadence> {
    Cadence::parse(cron).map_err(|source| ScheduleError::InvalidCadence {
        cron: cron.to_owned(),
        source,
    })
}

pub(super) fn next_fire(cron: &str, after: DateTime<Utc>) -> ScheduleResult<DateTime<Utc>> {
    cadence_of(cron)?
        .next_after(after)
        .map_err(|source| ScheduleError::InvalidCadence {
            cron: cron.to_owned(),
            source,
        })
}

pub(super) fn vet(request: &CreateScheduleRequest) -> ScheduleResult<()> {
    let name = request.name.trim();
    if name.is_empty() || name.chars().count() > MAX_SCHEDULE_NAME_LEN {
        return Err(ScheduleError::InvalidName);
    }
    if request.prompt.trim().is_empty() {
        return Err(ScheduleError::EmptyPrompt);
    }
    cadence_of(&request.cadence.cron).map(drop)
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
        cadence: ScheduleCadence { cron: row.cron },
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
        model: None,
        effort: None,
        message_id: MessageId::generate(),
        agent: row.agent_name.clone(),
        prompt: row.prompt.clone(),
        workspace: serde_json::from_value(row.workspace.clone())?,
        context: Vec::new(),
    })
}
