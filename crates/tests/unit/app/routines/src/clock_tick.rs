//! The clock's tick over the store: a due occurrence starts once, never twice,
//! and only on its own device.

use systemprompt_routines::clock::tick;
use systemprompt_routines::model::{DeviceId, RoutineRunState, RoutineRunTrigger};
use systemprompt_routines::store::{DeviceOwner, OutboxOp, StoredRoutine, StoredRoutines};

use crate::fixtures::{TestResult, scheduled, utc};
use crate::sync::id;

fn device(digit: char) -> Result<DeviceId, systemprompt_routines::RoutinesError> {
    DeviceId::try_new(digit.to_string().repeat(32))
}

fn store(updated: i64) -> Result<StoredRoutines, Box<dyn std::error::Error>> {
    let mut state = StoredRoutines::default();
    state.routines.push(StoredRoutine::new(
        id("r")?,
        scheduled("0 8 * * *", "UTC")?,
        updated,
    ));
    Ok(state)
}

#[test]
fn a_due_occurrence_starts_once() -> TestResult {
    let now = utc(2026, 3, 2, 8, 1);
    let mut state = store(utc(2026, 3, 1, 9, 0))?;
    let started = tick(&mut state, &device('a')?, now, |_| false)?;
    assert_eq!(started.len(), 1);
    let due = &started[0];
    assert_eq!(due.planned.due, utc(2026, 3, 2, 8, 0));
    assert_eq!(due.planned.trigger, RoutineRunTrigger::Schedule);
    let run = state.runs.iter().find(|run| run.id == due.run);
    assert_eq!(run.map(|run| run.state), Some(RoutineRunState::Running));
    assert!(
        state
            .outbox()
            .iter()
            .any(|op| matches!(op, OutboxOp::Run { run, .. } if *run == due.run))
    );
    let again = tick(&mut state, &device('a')?, now + 30_000, |_| false)?;
    assert!(again.is_empty());
    Ok(())
}

#[test]
fn nothing_starts_before_its_time_or_on_another_device() -> TestResult {
    let mut early = store(utc(2026, 3, 1, 9, 0))?;
    assert!(tick(&mut early, &device('a')?, utc(2026, 3, 2, 7, 0), |_| false)?.is_empty());
    let mut elsewhere = store(utc(2026, 3, 1, 9, 0))?;
    elsewhere.routines[0].owner = Some(Some(DeviceOwner {
        device: device('b')?,
        name: "PC".to_owned(),
    }));
    assert!(
        tick(&mut elsewhere, &device('a')?, utc(2026, 3, 2, 8, 1), |_| {
            false
        })?
        .is_empty()
    );
    assert!(elsewhere.runs.is_empty());
    Ok(())
}

#[test]
fn a_routine_still_going_records_the_occurrence_instead_of_starting_it() -> TestResult {
    let mut state = store(utc(2026, 3, 1, 9, 0))?;
    let started = tick(&mut state, &device('a')?, utc(2026, 3, 2, 8, 1), |_| true)?;
    assert!(started.is_empty());
    assert!(
        state
            .runs
            .iter()
            .all(|run| run.state != RoutineRunState::Running)
    );
    Ok(())
}
