//! The retry of a failed run, once its time came.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{ClockPlan, MissReason, PlanRecord, PlannedRun, RecordState};
use crate::model::RoutineRunTrigger;
use crate::store::{RetryPending, StoredRoutine};

pub fn retry_due(stored: &StoredRoutine, now: i64) -> Option<&RetryPending> {
    stored
        .retrying
        .as_ref()
        .filter(|pending| pending.due <= now)
}

pub fn retry_plan(stored: &StoredRoutine, now: i64, going: bool) -> Option<ClockPlan> {
    let pending = retry_due(stored, now)?;
    let enabled = stored.definition.enabled;
    let mut plan = ClockPlan::default();
    if enabled && going {
        plan.records.push(PlanRecord {
            due: pending.due,
            state: RecordState::Skipped,
            reason: MissReason::Overlap,
            attempt: Some(pending.attempt),
        });
    }
    if enabled && !going {
        plan.run = Some(PlannedRun {
            due: pending.due,
            trigger: RoutineRunTrigger::Retry,
            since: None,
            attempt: Some(pending.attempt),
            event: pending.event.clone(),
        });
    }
    Some(plan)
}
