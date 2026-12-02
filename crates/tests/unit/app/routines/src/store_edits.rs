//! Local edits, the outbox twin rule, clock writes and the in-memory storage.

use systemprompt_routines::clock::{ClockPlan, MissReason, PlanRecord, RecordState};
use systemprompt_routines::model::{RoutineRunState, RunId};
use systemprompt_routines::store::{
    LocalEdit, MemoryStorage, NewOp, OutboxOp, RetryPending, RoutineStorage, StoredRoutines,
    apply_edit, enqueue, take_plan,
};

use crate::fixtures::TestResult;
use crate::sync::{id, routine};

#[test]
fn an_edit_clears_the_conflict_and_a_pause_keeps_the_definition() -> TestResult {
    let mut state = StoredRoutines::default();
    apply_edit(
        &mut state,
        LocalEdit::Create {
            id: id("r")?,
            definition: routine("Digest")?,
        },
        10,
        None,
    )?;
    if let Some(stored) = state.routine_mut(&id("r")?) {
        stored.conflict = Some(5);
        stored.reason = Some("folder".to_owned());
    }
    apply_edit(&mut state, LocalEdit::Pause { id: id("r")? }, 20, None)?;
    let stored = state.routine(&id("r")?).cloned();
    assert!(
        stored
            .as_ref()
            .is_some_and(|stored| !stored.definition.enabled
                && stored.updated == 20
                && stored.reason.is_none())
    );
    assert_eq!(stored.and_then(|stored| stored.conflict), Some(5));
    apply_edit(
        &mut state,
        LocalEdit::Update {
            id: id("r")?,
            definition: routine("Digest 2")?,
        },
        30,
        None,
    )?;
    assert!(
        state
            .routine(&id("r")?)
            .is_some_and(|stored| stored.conflict.is_none())
    );
    assert!(
        apply_edit(
            &mut state,
            LocalEdit::Resume { id: id("missing")? },
            40,
            None
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn a_put_waiting_behind_the_first_entry_is_not_added_twice() -> TestResult {
    let mut state = StoredRoutines::default();
    enqueue(&mut state, NewOp::Put { routine: id("a")? }, None);
    enqueue(&mut state, NewOp::Put { routine: id("b")? }, None);
    enqueue(&mut state, NewOp::Put { routine: id("b")? }, None);
    enqueue(&mut state, NewOp::Put { routine: id("a")? }, None);
    let run = RunId::try_new("run_1")?;
    enqueue(
        &mut state,
        NewOp::Run {
            routine: id("a")?,
            run: run.clone(),
        },
        None,
    );
    enqueue(
        &mut state,
        NewOp::Run {
            routine: id("a")?,
            run,
        },
        None,
    );
    let kinds: Vec<(bool, String)> = state
        .outbox()
        .iter()
        .map(|op| (op.is_run(), op.routine().to_string()))
        .collect();
    assert_eq!(
        kinds,
        [
            (false, "a".to_owned()),
            (false, "b".to_owned()),
            (false, "a".to_owned()),
            (true, "a".to_owned())
        ]
    );
    Ok(())
}

#[test]
fn taking_a_plan_writes_the_key_drops_the_retry_and_records_the_history() -> TestResult {
    let mut state = StoredRoutines::default();
    apply_edit(
        &mut state,
        LocalEdit::Create {
            id: id("r")?,
            definition: routine("Digest")?,
        },
        10,
        None,
    )?;
    if let Some(stored) = state.routine_mut(&id("r")?) {
        stored.retrying = Some(RetryPending {
            due: 50,
            attempt: 1,
            event: None,
        });
    }
    let plan = ClockPlan {
        due: Some(100),
        run: None,
        records: vec![PlanRecord {
            due: 100,
            state: RecordState::Skipped,
            reason: MissReason::Overlap,
            attempt: None,
        }],
    };
    let made = take_plan(&mut state, &id("r")?, &plan)?;
    assert_eq!(made.len(), 1);
    let stored = state.routine(&id("r")?);
    assert!(stored.is_some_and(|stored| stored.due == Some(100) && stored.retrying.is_none()));
    assert_eq!(
        state
            .runs
            .first()
            .map(|run| (run.state, run.reason.clone())),
        Some((RoutineRunState::Skipped, Some("overlap".to_owned())))
    );
    assert!(
        state
            .outbox()
            .iter()
            .any(|op| matches!(op, OutboxOp::Run { .. }))
    );
    Ok(())
}

#[test]
fn a_removal_takes_its_runs_and_enqueues_its_revision() -> TestResult {
    let mut state = StoredRoutines::default();
    apply_edit(
        &mut state,
        LocalEdit::Create {
            id: id("r")?,
            definition: routine("Digest")?,
        },
        10,
        None,
    )?;
    if let Some(stored) = state.routine_mut(&id("r")?) {
        stored.revision = Some(4);
    }
    take_plan(
        &mut state,
        &id("r")?,
        &ClockPlan {
            due: Some(5),
            run: None,
            records: vec![PlanRecord {
                due: 5,
                state: RecordState::Missed,
                reason: MissReason::Closed,
                attempt: None,
            }],
        },
    )?;
    apply_edit(&mut state, LocalEdit::Remove { id: id("r")? }, 20, None)?;
    assert!(state.routines.is_empty() && state.runs.is_empty());
    assert!(matches!(
        state.outbox().last(),
        Some(OutboxOp::Delete {
            revision: Some(4),
            ..
        })
    ));
    Ok(())
}

#[test]
fn the_memory_storage_round_trips_the_store() -> TestResult {
    let storage = MemoryStorage::new();
    assert_eq!(storage.load()?, StoredRoutines::default());
    let mut state = StoredRoutines::default();
    apply_edit(
        &mut state,
        LocalEdit::Create {
            id: id("r")?,
            definition: routine("Digest")?,
        },
        10,
        None,
    )?;
    storage.save(&state)?;
    assert_eq!(storage.load()?, state);
    Ok(())
}
