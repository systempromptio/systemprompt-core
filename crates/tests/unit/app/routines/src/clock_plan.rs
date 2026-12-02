//! The clock's plan, missed-run policy, pause and retry, ported from the
//! desktop app's clock tests.

use systemprompt_routines::clock::{
    ClockPlan, HOUR, MissReason, PlanInput, PlanRecord, PlannedRun, RecordState, next_run,
    occurrences, plan, retry_plan,
};
use systemprompt_routines::model::{RoutineDefinition, RoutineId, RoutineRunTrigger};
use systemprompt_routines::store::{RetryPending, StoredRoutine};

use crate::fixtures::{TestResult, scheduled, utc};

const fn record(due: i64, state: RecordState, reason: MissReason) -> PlanRecord {
    PlanRecord {
        due,
        state,
        reason,
        attempt: None,
    }
}

fn run(due: i64, trigger: RoutineRunTrigger, since: Option<i64>) -> PlannedRun {
    PlannedRun {
        due,
        trigger,
        since,
        attempt: None,
        event: None,
    }
}

fn hourly(options: serde_json::Value) -> Result<RoutineDefinition, serde_json::Error> {
    let mut definition = scheduled("0 * * * *", "Europe/Madrid")?;
    definition.options = serde_json::from_value(options)?;
    Ok(definition)
}

fn input(past: &[i64], now: i64) -> PlanInput<'_> {
    PlanInput {
        past,
        oldest: past.first().copied().unwrap_or(now),
        next: None,
        now,
        going: false,
    }
}

fn decide(definition: &RoutineDefinition, past: &[i64], now: i64, going: bool) -> ClockPlan {
    let next = next_run(definition, now);
    let oldest = past.first().copied().unwrap_or(now);
    plan(
        definition,
        PlanInput {
            past,
            oldest,
            next,
            now,
            going,
        },
    )
}

#[test]
fn on_time_runs_and_older_ones_are_grouped_when_recent() -> TestResult {
    let at = utc(2026, 11, 16, 12, 0);
    let definition = hourly(serde_json::json!({}))?;
    let only = [at];
    assert_eq!(
        plan(&definition, input(&only, at)),
        ClockPlan {
            due: Some(at),
            run: Some(run(at, RoutineRunTrigger::Schedule, None)),
            records: vec![]
        }
    );
    let two = [at - HOUR, at];
    assert_eq!(
        plan(&definition, input(&two, at)),
        ClockPlan {
            due: Some(at),
            run: Some(run(at, RoutineRunTrigger::Schedule, Some(at - HOUR))),
            records: vec![record(at - HOUR, RecordState::Missed, MissReason::Grouped)],
        }
    );
    let none = hourly(serde_json::json!({ "recover": "none" }))?;
    assert_eq!(
        plan(&none, input(&two, at)),
        ClockPlan {
            due: Some(at),
            run: Some(run(at, RoutineRunTrigger::Schedule, None)),
            records: vec![record(at - HOUR, RecordState::Missed, MissReason::Closed)],
        }
    );
    Ok(())
}

#[test]
fn a_run_skipped_for_an_overlap_groups_nothing() -> TestResult {
    let at = utc(2026, 11, 16, 12, 0);
    let past = [at - 2 * HOUR, at - HOUR];
    let decided = plan(
        &hourly(serde_json::json!({}))?,
        PlanInput {
            past: &past,
            oldest: past[0],
            next: None,
            now: at,
            going: true,
        },
    );
    assert_eq!(
        decided,
        ClockPlan {
            due: Some(at - HOUR),
            run: None,
            records: vec![
                record(at - 2 * HOUR, RecordState::Missed, MissReason::Closed),
                record(at - HOUR, RecordState::Skipped, MissReason::Overlap),
            ],
        }
    );
    Ok(())
}

#[test]
fn five_missed_within_the_hours_start_one_catch_up() -> TestResult {
    let definition = hourly(serde_json::json!({}))?;
    let now = utc(2026, 11, 16, 8, 30);
    let past = occurrences(&definition, utc(2026, 11, 16, 3, 30), now);
    assert_eq!(past.len(), 5);
    let decided = decide(&definition, &past, now, false);
    assert_eq!(
        decided.run,
        Some(run(
            utc(2026, 11, 16, 8, 0),
            RoutineRunTrigger::CatchUp,
            Some(utc(2026, 11, 16, 4, 0))
        ))
    );
    assert_eq!(decided.records.len(), 4);
    assert!(
        decided
            .records
            .iter()
            .all(|found| found.reason == MissReason::Grouped)
    );
    Ok(())
}

#[test]
fn outside_the_hours_or_close_to_the_next_run_nothing_catches_up() -> TestResult {
    let daily = scheduled("0 5 * * *", "Europe/Madrid")?;
    let late = utc(2026, 11, 16, 16, 30);
    let past = occurrences(&daily, utc(2026, 11, 16, 3, 30), late);
    assert_eq!(past, vec![utc(2026, 11, 16, 4, 0)]);
    let decided = decide(&daily, &past, late, false);
    assert_eq!(
        (decided.run, decided.records),
        (
            None,
            vec![record(past[0], RecordState::Missed, MissReason::Closed)]
        )
    );
    let definition = hourly(serde_json::json!({}))?;
    let soon = utc(2026, 11, 16, 8, 50);
    let past = occurrences(&definition, utc(2026, 11, 16, 3, 30), soon);
    let decided = decide(&definition, &past, soon, false);
    assert!(decided.run.is_none());
    assert!(
        decided
            .records
            .iter()
            .all(|found| found.reason == MissReason::Closed)
    );
    assert_eq!(decided.records.len(), 5);
    let none = hourly(serde_json::json!({ "recover": "none" }))?;
    let opened = utc(2026, 11, 16, 8, 30);
    let decided = decide(
        &none,
        &occurrences(&none, utc(2026, 11, 16, 3, 30), opened),
        opened,
        false,
    );
    assert!(decided.run.is_none());
    assert_eq!(decided.records.len(), 5);
    Ok(())
}

#[test]
fn a_schedule_that_never_runs_has_no_next_time() -> TestResult {
    let now = utc(2026, 11, 16, 12, 0);
    assert_eq!(next_run(&scheduled("0 8 30 2 *", "UTC")?, now), None);
    assert_eq!(next_run(&scheduled("61 8 * * *", "UTC")?, now), None);
    assert_eq!(
        occurrences(&scheduled("0 8 30 2 *", "UTC")?, now - 1000 * HOUR, now).len(),
        0
    );
    assert_eq!(
        next_run(&scheduled("0 9 * * *", "Mars/Olympus")?, now),
        None
    );
    Ok(())
}

#[test]
fn a_paused_routine_has_nothing_due_and_a_resume_misses_nothing() -> TestResult {
    let mut definition = scheduled("0 * * * *", "UTC")?;
    definition.enabled = false;
    let now = utc(2026, 11, 16, 12, 0);
    assert_eq!(next_run(&definition, now), None);
    assert_eq!(occurrences(&definition, now - 5 * HOUR, now).len(), 0);
    definition.enabled = true;
    let mut stored = StoredRoutine::new(RoutineId::try_new("rtn_1")?, definition, now);
    stored.due = Some(now - 5 * HOUR);
    let floor = systemprompt_routines::clock::floor(&stored);
    assert_eq!(floor, now);
    assert_eq!(
        occurrences(&stored.definition, floor, now + 30 * 60_000).len(),
        0
    );
    Ok(())
}

#[test]
fn a_retry_runs_skips_for_an_overlap_or_drops_when_paused() -> TestResult {
    let now = utc(2026, 11, 16, 12, 0);
    let mut stored = StoredRoutine::new(
        RoutineId::try_new("rtn_1")?,
        scheduled("0 9 * * *", "UTC")?,
        now - HOUR,
    );
    stored.retrying = Some(RetryPending {
        due: now - 1,
        attempt: 1,
        event: None,
    });
    let ran = retry_plan(&stored, now, false).and_then(|decided| decided.run);
    assert_eq!(
        ran.map(|found| (found.trigger, found.attempt)),
        Some((RoutineRunTrigger::Retry, Some(1)))
    );
    let skipped = retry_plan(&stored, now, true).map(|decided| decided.records);
    assert_eq!(skipped.map(|records| records.len()), Some(1));
    stored.definition.enabled = false;
    assert_eq!(retry_plan(&stored, now, false), Some(ClockPlan::default()));
    assert_eq!(retry_plan(&stored, now - 10, false), None);
    Ok(())
}
