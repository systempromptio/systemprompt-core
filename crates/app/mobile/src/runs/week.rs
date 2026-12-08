//! [`ScheduleWeekRuns`]: the runs each schedule started in the last seven
//! days, read from the caller's session list, for a week grid that marks a
//! day by what really ran rather than by the clock.
//!
//! The read pages `GET /sessions?origin=schedule`, once for live runs and
//! once for archived ones (the list filters on archived by equality), newest
//! change first, and
//! stops at the first run last changed before the window opened: a run
//! started inside the window was changed inside it too, so nothing older
//! can belong to it. A run's `started_at` is when its schedule fired it, and
//! its `state` is the session's own [`SessionState`]. The instance does not
//! serve a run's due time or a fire it missed, so neither is reported.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Duration, Utc};
use systemprompt_harness::client::core::ClientContext;
use systemprompt_identifiers::{ContextId, ScheduledJobId};
use systemprompt_models::sessions::{
    SessionListQuery, SessionOrigin, SessionProvenance, SessionState, SessionSummary,
};

use crate::error::MobileError;
use crate::features;

const WEEK_DAYS: i64 = 7;
const PAGE: u32 = 100;
const MAX_PAGES: usize = 20;

/// One run a schedule started.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WeekRun {
    pub context_id: ContextId,
    pub started_at: DateTime<Utc>,
    pub state: SessionState,
}

/// One schedule's runs in the window, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ScheduleWeekRuns {
    pub schedule: ScheduledJobId,
    pub runs: Vec<WeekRun>,
}

/// The runs of the seven days before `now`, per schedule. `complete` is
/// false when the page budget ran out before the window start was reached,
/// so older runs in the window may be missing.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WeekRunsSnapshot {
    pub since: DateTime<Utc>,
    pub until: DateTime<Utc>,
    pub schedules: Vec<ScheduleWeekRuns>,
    pub complete: bool,
}

pub(crate) async fn read(context: ClientContext) -> Result<WeekRunsSnapshot, MobileError> {
    let until = context.now();
    let since = until - Duration::days(WEEK_DAYS);
    let (sessions, complete) = features::call(context, move |context| async move {
        let mut sessions = Vec::new();
        let mut complete = true;
        for archived in [false, true] {
            let mut cursor = None;
            let mut finished = false;
            for _ in 0..MAX_PAGES {
                let query = SessionListQuery {
                    archived,
                    cursor,
                    limit: Some(PAGE),
                    origin: Some(SessionOrigin::Schedule),
                    ..SessionListQuery::default()
                };
                let page = context.phone().list_sessions(&query).await?;
                let reached_window_start = page
                    .sessions
                    .last()
                    .is_none_or(|last| last.updated_at < since);
                sessions.extend(page.sessions);
                match page.next_cursor {
                    Some(next) if !reached_window_start => cursor = Some(next),
                    Some(_) | None => {
                        finished = true;
                        break;
                    },
                }
            }
            complete &= finished;
        }
        Ok((sessions, complete))
    })
    .await?;
    let mut week = week_runs_of(&sessions, since, until);
    week.complete = complete;
    Ok(week)
}

/// Groups scheduled runs started in `[since, until)` by the schedule that
/// started them, schedules and runs in start order. A session no schedule
/// started is left out.
#[must_use]
pub fn week_runs_of(
    sessions: &[SessionSummary],
    since: DateTime<Utc>,
    until: DateTime<Utc>,
) -> WeekRunsSnapshot {
    let mut runs: Vec<(&ScheduledJobId, WeekRun)> = sessions
        .iter()
        .filter(|session| session.created_at >= since && session.created_at < until)
        .filter_map(|session| match &session.provenance {
            SessionProvenance::Schedule { schedule_id } => Some((
                schedule_id,
                WeekRun {
                    context_id: session.context_id.clone(),
                    started_at: session.created_at,
                    state: session.state,
                },
            )),
            SessionProvenance::Instance | SessionProvenance::Device { .. } => None,
        })
        .collect();
    runs.sort_by_key(|(_, run)| run.started_at);
    let mut schedules: Vec<ScheduleWeekRuns> = Vec::new();
    for (schedule, run) in runs {
        match schedules
            .iter_mut()
            .find(|entry| &entry.schedule == schedule)
        {
            Some(entry) => entry.runs.push(run),
            None => schedules.push(ScheduleWeekRuns {
                schedule: schedule.clone(),
                runs: vec![run],
            }),
        }
    }
    WeekRunsSnapshot {
        since,
        until,
        schedules,
        complete: true,
    }
}
