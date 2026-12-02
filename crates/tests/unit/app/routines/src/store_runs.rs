//! A run's life in the store after the clock started it: its prompt, its
//! end with the retry its routine plans, and the runs a closed app left
//! going.

use systemprompt_routines::clock::{MINUTE, tick};
use systemprompt_routines::model::{
    RoutineConversation, RoutineFailure, RoutineFailureCode, RoutineRunState,
};
use systemprompt_routines::store::{
    OutboxOp, RESTART, RunEnd, StoredRoutine, StoredRoutines, begin_run, end_run, run_of_session,
    run_prompt, settle_runs,
};

use crate::fixtures::{TestResult, scheduled, utc};
use crate::sync::id;

fn started()
-> Result<(StoredRoutines, systemprompt_routines::model::RunId), Box<dyn std::error::Error>> {
    let mut state = StoredRoutines::default();
    state.routines.push(StoredRoutine::new(
        id("r")?,
        scheduled("0 8 * * *", "UTC")?,
        utc(2026, 3, 1, 9, 0),
    ));
    let device = systemprompt_routines::model::DeviceId::try_new("a".repeat(32))?;
    let due = tick(&mut state, &device, utc(2026, 3, 2, 8, 1), |_| false)?;
    let run = due.first().ok_or("nothing came due")?.run.clone();
    Ok((state, run))
}

fn failure() -> RoutineFailure {
    RoutineFailure {
        code: RoutineFailureCode::Failed,
        message: "boom".to_owned(),
        retryable: true,
        fields: None,
    }
}

#[test]
fn a_catch_up_prompt_says_since_when() -> TestResult {
    let (state, _) = started()?;
    let stored = &state.routines[0];
    let plain = run_prompt(stored, None).ok_or("no prompt")?;
    assert_eq!(plain.text, "Summarise.");
    let caught = run_prompt(stored, Some(utc(2026, 3, 1, 8, 0))).ok_or("no prompt")?;
    assert!(caught.text.starts_with("This is a catch-up run"));
    assert!(caught.text.ends_with("Summarise."));
    assert!(caught.text.contains("(UTC)"));
    Ok(())
}

#[test]
fn a_finished_run_records_its_end_and_reports_it() -> TestResult {
    let (mut state, run) = started()?;
    let conversation = RoutineConversation::Session {
        server: "local".to_owned(),
        session: "ses_1".to_owned(),
        anchor: "ses_1".to_owned(),
    };
    begin_run(&mut state, &run, conversation, None)?;
    assert_eq!(
        run_of_session(&state, "ses_1").map(|found| &found.id),
        Some(&run)
    );
    end_run(&mut state, &run, RunEnd::Finished, utc(2026, 3, 2, 8, 9))?;
    let ended = state
        .runs
        .iter()
        .find(|found| found.id == run)
        .ok_or("gone")?;
    assert_eq!(ended.state, RoutineRunState::Ok);
    assert_eq!(ended.finished, Some(utc(2026, 3, 2, 8, 9)));
    assert!(
        state
            .outbox()
            .iter()
            .any(|op| matches!(op, OutboxOp::Run { run: own, .. } if *own == run))
    );
    Ok(())
}

#[test]
fn a_failed_run_plans_the_default_retry() -> TestResult {
    let (mut state, run) = started()?;
    end_run(
        &mut state,
        &run,
        RunEnd::Failed(failure()),
        utc(2026, 3, 2, 8, 9),
    )?;
    let retrying = state.routines[0].retrying.clone().ok_or("no retry")?;
    assert_eq!(retrying.attempt, 1);
    assert_eq!(retrying.due, utc(2026, 3, 2, 8, 9) + 5 * MINUTE);
    Ok(())
}

#[test]
fn a_cancelled_run_plans_no_retry() -> TestResult {
    let (mut state, run) = started()?;
    end_run(&mut state, &run, RunEnd::Cancelled, utc(2026, 3, 2, 8, 9))?;
    assert!(state.routines[0].retrying.is_none());
    let ended = state
        .runs
        .iter()
        .find(|found| found.id == run)
        .ok_or("gone")?;
    assert_eq!(ended.state, RoutineRunState::Cancelled);
    Ok(())
}

#[test]
fn a_run_left_going_is_settled_failed_on_restart() -> TestResult {
    let (mut state, run) = started()?;
    let cut = settle_runs(
        &mut state,
        utc(2026, 3, 2, 9, 0),
        utc(2026, 3, 2, 9, 0),
        |_| false,
    )?;
    assert_eq!(cut, vec![run.clone()]);
    let ended = state
        .runs
        .iter()
        .find(|found| found.id == run)
        .ok_or("gone")?;
    assert_eq!(ended.state, RoutineRunState::Failed);
    assert_eq!(ended.reason.as_deref(), Some(RESTART));
    let (mut live, _) = started()?;
    assert!(
        settle_runs(
            &mut live,
            utc(2026, 3, 2, 9, 0),
            utc(2026, 3, 2, 9, 0),
            |_| true
        )?
        .is_empty()
    );
    Ok(())
}
