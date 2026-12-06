//! Scheduled sessions: a stored prompt, workspace, agent and schedule that
//! starts a `Remote` session each time it fires.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{AgentName, ModelId, ScheduledJobId};

use super::remote::WorkspaceSource;

/// When a schedule fires: a cron expression in the dialect of core's
/// scheduler, matched against wall-clock times in `time_zone` (an IANA name
/// such as `Europe/London`), or in UTC when it is absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleCadence {
    pub cron: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
}

/// `POST` [`crate::ApiPaths::SESSION_SCHEDULES`].
///
/// A schedule always starts
/// `Remote` sessions, so it carries no mode: it must not depend on a user's
/// machine being on. It belongs to the caller. `model` is the model each
/// session it starts runs on, as a start's `model` names it; absent, the
/// agent's own. Create and edit trim it and refuse one that is blank or
/// overlong. A schedule with no `cadence` never fires on its own: it runs
/// only when its owner starts it (run now).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateScheduleRequest {
    pub name: String,
    pub agent: AgentName,
    pub prompt: String,
    pub workspace: WorkspaceSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadence: Option<ScheduleCadence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelId>,
}

/// `PUT` [`crate::ApiPaths::SESSION_SCHEDULE_ROUTE`]: replace one schedule.
///
/// The body is a whole schedule, as on create: what it runs and when.
/// Whether the schedule is paused is not part of it and is kept.
pub type UpdateScheduleRequest = CreateScheduleRequest;

/// Why a schedule is not firing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchedulePauseReason {
    ByOwner,
    RepeatedFailure,
    AgentNotPermitted,
}

/// Whether a schedule fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ScheduleState {
    Active,
    Paused { reason: SchedulePauseReason },
}

/// One row of `GET` [`crate::ApiPaths::SESSION_SCHEDULES`].
///
/// The caller's own schedules only. `consecutive_failures` counts the fires
/// since the last one that started a session: zero when the last fire did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleSummary {
    pub id: ScheduledJobId,
    pub name: String,
    pub agent: AgentName,
    pub workspace: WorkspaceSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadence: Option<ScheduleCadence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelId>,
    pub state: ScheduleState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_fire_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_fired_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub consecutive_failures: u32,
    pub created_at: DateTime<Utc>,
}

/// `GET` [`crate::ApiPaths::SESSION_SCHEDULE_ROUTE`]: one schedule in full.
///
/// The summary's fields sit beside `prompt` in one object, so the body also
/// reads as a [`ScheduleSummary`]. Together they are what an edit sends back
/// as an [`UpdateScheduleRequest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleDetail {
    #[serde(flatten)]
    pub summary: ScheduleSummary,
    pub prompt: String,
}

/// `PUT` [`crate::ApiPaths::SESSION_SCHEDULE_PAUSE_ROUTE`]: pause or resume
/// one of the caller's schedules. Resuming clears a self-imposed pause too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetSchedulePausedRequest {
    pub paused: bool,
}

/// The paging of `GET` [`crate::ApiPaths::SESSION_SCHEDULES`], the shape of
/// [`super::SessionListQuery`]'s: an opaque `cursor` from the previous
/// page's `next_cursor` and a page `limit`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleListQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// One page of `GET` [`crate::ApiPaths::SESSION_SCHEDULES`], paged as
/// [`super::SessionPage`] is: `next_cursor` is absent on the last page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulePage {
    pub schedules: Vec<ScheduleSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}
