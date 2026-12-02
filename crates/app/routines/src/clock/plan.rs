//! What the clock does with the occurrences of a routine that came due.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{GRACE, HOUR, HOURS, SOON};
use crate::model::{RoutineDefinition, RoutineRunEvent, RoutineRunState, RoutineRunTrigger};

/// Why an occurrence did not run as scheduled, as the run's reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MissReason {
    Closed,
    Grouped,
    Overlap,
    Restart,
    Start,
}

impl MissReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Grouped => "grouped",
            Self::Overlap => "overlap",
            Self::Restart => "restart",
            Self::Start => "start",
        }
    }
}

/// Whether an occurrence that did not run was missed or skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecordState {
    Missed,
    Skipped,
}

impl RecordState {
    pub const fn run_state(self) -> RoutineRunState {
        match self {
            Self::Missed => RoutineRunState::Missed,
            Self::Skipped => RoutineRunState::Skipped,
        }
    }
}

/// An occurrence that does not run, for the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanRecord {
    pub due: i64,
    pub state: RecordState,
    pub reason: MissReason,
    pub attempt: Option<u32>,
}

/// The occurrence that runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedRun {
    pub due: i64,
    pub trigger: RoutineRunTrigger,
    pub since: Option<i64>,
    pub attempt: Option<u32>,
    pub event: Option<RoutineRunEvent>,
}

/// What to write and start for a routine's due occurrences.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClockPlan {
    pub due: Option<i64>,
    pub run: Option<PlannedRun>,
    pub records: Vec<PlanRecord>,
}

/// The facts `plan` decides on.
#[derive(Debug, Clone, Copy)]
pub struct PlanInput<'a> {
    pub past: &'a [i64],
    pub oldest: i64,
    pub next: Option<i64>,
    pub now: i64,
    pub going: bool,
}

fn recovery(definition: &RoutineDefinition) -> Option<f64> {
    if definition.option_str("recover") == Some("none") {
        return None;
    }
    let hours = match definition.options.get("catchUp") {
        None | Some(serde_json::Value::Null) => HOURS,
        Some(serde_json::Value::Number(number)) => number.as_f64()?,
        Some(serde_json::Value::String(text)) => text.trim().parse().ok()?,
        Some(_) => return None,
    };
    (hours.is_finite() && hours > 0.0).then_some(hours)
}

const fn missed(due: i64, reason: MissReason) -> PlanRecord {
    PlanRecord {
        due,
        state: RecordState::Missed,
        reason,
        attempt: None,
    }
}

pub fn plan(definition: &RoutineDefinition, input: PlanInput<'_>) -> ClockPlan {
    let Some(&due) = input.past.last() else {
        return ClockPlan::default();
    };
    let on_time = input.now - due <= GRACE;
    let missed_ones = if on_time {
        &input.past[..input.past.len() - 1]
    } else {
        input.past
    };
    let newest = missed_ones.last().copied();
    let soon = input.next.is_some_and(|next| next - input.now < SOON);
    let recovered = match (newest, recovery(definition)) {
        (Some(newest), Some(hours)) => {
            (input.now - newest) as f64 <= hours * HOUR as f64 && (on_time || !soon)
        },
        _ => false,
    };
    let runs = on_time || recovered;
    let reason = if runs && recovered && !input.going {
        MissReason::Grouped
    } else {
        MissReason::Closed
    };
    let mut records: Vec<PlanRecord> = missed_ones
        .iter()
        .filter(|occurrence| !runs || **occurrence != due)
        .map(|occurrence| missed(*occurrence, reason))
        .collect();
    if !runs {
        return ClockPlan {
            due: Some(due),
            run: None,
            records,
        };
    }
    if input.going {
        records.push(PlanRecord {
            due,
            state: RecordState::Skipped,
            reason: MissReason::Overlap,
            attempt: None,
        });
        return ClockPlan {
            due: Some(due),
            run: None,
            records,
        };
    }
    let trigger = if definition.once.is_some() {
        RoutineRunTrigger::Once
    } else if on_time {
        RoutineRunTrigger::Schedule
    } else {
        RoutineRunTrigger::CatchUp
    };
    let run = PlannedRun {
        due,
        trigger,
        since: recovered.then_some(input.oldest),
        attempt: None,
        event: None,
    };
    ClockPlan {
        due: Some(due),
        run: Some(run),
        records,
    }
}
