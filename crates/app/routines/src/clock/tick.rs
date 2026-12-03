//! One tick of the local clock over the store: due occurrences recorded, the
//! runs to start named.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{
    ClockPlan, PlanInput, PlannedRun, finished, floor, next_run, occurrences, oldest, plan,
    retry_plan,
};
use crate::RoutinesError;
use crate::model::{DeviceId, RoutineId, RoutineRunState, RoutineRunTrigger, RunId};
use crate::store::{NewOp, StoredRoutines, StoredRun, enqueue, take_plan};

/// A run the clock started in the store; the host begins its session now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueRun {
    pub routine: RoutineId,
    pub run: RunId,
    pub planned: PlannedRun,
}

fn plan_of(state: &StoredRoutines, at: usize, now: i64, going: bool) -> ClockPlan {
    let stored = &state.routines[at];
    if let Some(retry) = retry_plan(stored, now, going) {
        return retry;
    }
    let definition = &stored.definition;
    let past = occurrences(definition, floor(stored), now);
    plan(
        definition,
        PlanInput {
            past: &past,
            oldest: oldest(stored),
            next: next_run(definition, now),
            now,
            going,
        },
    )
}

fn start(
    state: &mut StoredRoutines,
    routine: &RoutineId,
    planned: PlannedRun,
    now: i64,
) -> Result<DueRun, RoutinesError> {
    let stored = state
        .routine_mut(routine)
        .ok_or_else(|| RoutinesError::UnknownRoutine {
            routine: routine.to_string(),
        })?;
    if planned.trigger != RoutineRunTrigger::Manual {
        stored.due = Some(stored.due.map_or(planned.due, |due| due.max(planned.due)));
    }
    let title = stored.definition.name.clone();
    let account = stored.account.clone();
    let run = RunId::try_new(format!("occ_{}", uuid::Uuid::new_v4().simple()))?;
    state.runs.insert(
        0,
        StoredRun {
            id: run.clone(),
            routine: routine.clone(),
            anchor: None,
            trigger: planned.trigger,
            title,
            due: Some(planned.due),
            event: planned.event.clone(),
            attempt: planned.attempt,
            started: Some(now),
            state: RoutineRunState::Running,
            reason: None,
            finished: None,
            viewed: false,
            prompt: None,
            transcript: None,
            conversation: None,
            question: None,
            failure: None,
        },
    );
    enqueue(
        state,
        NewOp::Run {
            routine: routine.clone(),
            run: run.clone(),
        },
        account,
    );
    Ok(DueRun {
        routine: routine.clone(),
        run,
        planned,
    })
}

pub fn start_now(
    state: &mut StoredRoutines,
    routine: &RoutineId,
    now: i64,
) -> Result<DueRun, RoutinesError> {
    let planned = PlannedRun {
        due: now,
        trigger: RoutineRunTrigger::Manual,
        since: None,
        attempt: None,
        event: None,
    };
    start(state, routine, planned, now)
}

pub fn tick(
    state: &mut StoredRoutines,
    device: &DeviceId,
    now: i64,
    going: impl Fn(&RoutineId) -> bool,
) -> Result<Vec<DueRun>, RoutinesError> {
    let mut started = Vec::new();
    for at in 0..state.routines.len() {
        let stored = &state.routines[at];
        if !stored.runs_on(device) || finished(stored) {
            continue;
        }
        let id = stored.id.clone();
        let planned = plan_of(state, at, now, going(&id));
        if planned == ClockPlan::default() {
            continue;
        }
        take_plan(state, &id, &planned)?;
        if let Some(run) = planned.run {
            started.push(start(state, &id, run, now)?);
        }
    }
    Ok(started)
}
