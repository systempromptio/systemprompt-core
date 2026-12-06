//! The schedules page as a view reads it.
//!
//! Each schedule comes with its agent, cadence, pause and fire times and
//! whether a change to it is in flight; beside them a create in flight, what
//! the last change did (saved, deleted, fired, refused), and the page's phase,
//! which says loading, empty, stale or failed. `name_of` names a schedule a
//! note is about, by its id when it has left the list. The client machines and
//! the phone's snapshot each reduce themselves to a [`SchedulesView`]; a
//! surface draws only this.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{AgentName, ContextId, ScheduledJobId};
use systemprompt_models::sessions::{SchedulePauseReason, ScheduleState, ScheduleSummary};

use systemprompt_models::session::phase::Phase;

/// One schedule: `paused` is why it does not fire, `None` while active;
/// `cron` is `None` for one that runs only when its owner starts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleLine {
    pub id: ScheduledJobId,
    pub name: String,
    pub agent: AgentName,
    pub cron: Option<String>,
    pub paused: Option<SchedulePauseReason>,
    pub next_fire_at: Option<DateTime<Utc>>,
    pub last_fired_at: Option<DateTime<Utc>>,
    pub changing: bool,
}

/// What the last change did. A refusal names the schedule it was for;
/// `None` is a create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleNote<F> {
    Saved {
        schedule: ScheduledJobId,
    },
    Deleted {
        schedule: ScheduledJobId,
    },
    Fired {
        schedule: ScheduledJobId,
        run: ContextId,
    },
    Refused {
        schedule: Option<ScheduledJobId>,
        fault: F,
    },
}

/// The schedules page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulesView<F> {
    pub phase: Phase<F>,
    pub schedules: Vec<ScheduleLine>,
    pub creating: bool,
    pub note: Option<ScheduleNote<F>>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

impl ScheduleLine {
    #[must_use]
    pub fn of(summary: &ScheduleSummary, changing: &[Option<ScheduledJobId>]) -> Self {
        Self {
            id: summary.id.clone(),
            name: summary.name.clone(),
            agent: summary.agent.clone(),
            cron: summary.cadence.as_ref().map(|cadence| cadence.cron.clone()),
            paused: match summary.state {
                ScheduleState::Active => None,
                ScheduleState::Paused { reason } => Some(reason),
            },
            next_fire_at: summary.next_fire_at,
            last_fired_at: summary.last_fired_at,
            changing: changing.iter().flatten().any(|id| *id == summary.id),
        }
    }
}

impl<F> SchedulesView<F> {
    #[must_use]
    pub fn of(
        phase: Phase<F>,
        schedules: &[ScheduleSummary],
        changing: &[Option<ScheduledJobId>],
        note: Option<ScheduleNote<F>>,
        refreshed_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            phase,
            schedules: schedules
                .iter()
                .map(|summary| ScheduleLine::of(summary, changing))
                .collect(),
            creating: changing.iter().any(Option::is_none),
            note,
            refreshed_at,
        }
    }

    #[must_use]
    pub fn name_of<'a>(&'a self, schedule: &'a ScheduledJobId) -> &'a str {
        self.schedules
            .iter()
            .find(|line| line.id == *schedule)
            .map_or_else(|| schedule.as_str(), |line| line.name.as_str())
    }
}
