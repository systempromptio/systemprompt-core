//! Daylight-saving gaps and overlaps, and one-time routines, ported from the
//! desktop app's clock tests.

use systemprompt_routines::clock::{PlanInput, finished, next_run, occurrences, plan};
use systemprompt_routines::model::{RoutineId, RoutineOnce, RoutineRunTrigger};
use systemprompt_routines::store::StoredRoutine;

use crate::fixtures::{TestResult, scheduled, utc};

#[test]
fn the_skipped_half_past_two_runs_once_right_after_the_jump() -> TestResult {
    let definition = scheduled("30 2 * * *", "Europe/Madrid")?;
    let first = next_run(&definition, utc(2026, 3, 28, 12, 0));
    assert_eq!(first, Some(utc(2026, 3, 29, 1, 30)));
    let second = next_run(&definition, utc(2026, 3, 29, 1, 31));
    assert_eq!(second, Some(utc(2026, 3, 30, 0, 30)));
    let found = occurrences(&definition, utc(2026, 3, 28, 12, 0), utc(2026, 3, 30, 1, 0));
    assert_eq!(
        found,
        vec![utc(2026, 3, 29, 1, 30), utc(2026, 3, 30, 0, 30)]
    );
    Ok(())
}

#[test]
fn the_half_past_two_that_happens_twice_runs_once() -> TestResult {
    let definition = scheduled("30 2 * * *", "Europe/Madrid")?;
    assert_eq!(
        next_run(&definition, utc(2026, 10, 24, 12, 0)),
        Some(utc(2026, 10, 25, 0, 30))
    );
    assert_eq!(
        next_run(&definition, utc(2026, 10, 25, 0, 31)),
        Some(utc(2026, 10, 26, 1, 30))
    );
    let found = occurrences(
        &definition,
        utc(2026, 10, 24, 12, 0),
        utc(2026, 10, 26, 2, 0),
    );
    assert_eq!(
        found,
        vec![utc(2026, 10, 25, 0, 30), utc(2026, 10, 26, 1, 30)]
    );
    Ok(())
}

#[test]
fn a_one_time_routine_runs_once_then_is_finished() -> TestResult {
    let at = utc(2026, 11, 16, 9, 0);
    let mut definition = scheduled("0 9 * * *", "UTC")?;
    definition.schedule = None;
    definition.once = Some(RoutineOnce { at });
    assert_eq!(next_run(&definition, at - 1), Some(at));
    assert_eq!(next_run(&definition, at), None);
    let past = occurrences(&definition, at - 60_000, at + 60_000);
    assert_eq!(past, vec![at]);
    let decided = plan(
        &definition,
        PlanInput {
            past: &past,
            oldest: at,
            next: None,
            now: at + 60_000,
            going: false,
        },
    );
    assert_eq!(
        decided.run.map(|found| found.trigger),
        Some(RoutineRunTrigger::Once)
    );
    let mut stored = StoredRoutine::new(RoutineId::try_new("rtn_once")?, definition, at - HOUR_MS);
    assert!(!finished(&stored));
    stored.due = Some(at);
    assert!(finished(&stored));
    Ok(())
}

const HOUR_MS: i64 = 3_600_000;
