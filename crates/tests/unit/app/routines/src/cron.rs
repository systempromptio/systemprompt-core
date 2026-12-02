//! What keeps a cron from running, ported from the desktop app's cron tests.

use systemprompt_routines::clock::{CronProblem, cron_problem};

#[test]
fn each_cron_is_judged() {
    let cases = [
        ("0 8 * * 1-5", None),
        ("*/15 * * * *", None),
        ("5 4 * * sun", None),
        ("0 8 29 2 *", None),
        ("0 7 31 * *", None),
        ("0 8 30 2 *", Some(CronProblem::Never)),
        ("0 8 31 4,6,9,11 *", Some(CronProblem::Never)),
        ("61 8 * * *", Some(CronProblem::Minute)),
        ("0 24 * * *", Some(CronProblem::Hour)),
        ("0 8 0 * *", Some(CronProblem::Day)),
        ("0 8 32 * *", Some(CronProblem::Day)),
        ("0 8 * 13 *", Some(CronProblem::Month)),
        ("0 8 * * 8", Some(CronProblem::Weekday)),
        ("*/0 8 * * *", Some(CronProblem::Minute)),
        ("0 8 * * 5-1", Some(CronProblem::Weekday)),
        ("0 8 30 2", Some(CronProblem::Count)),
        ("", Some(CronProblem::Count)),
        ("0 0 8 * * *", Some(CronProblem::Count)),
    ];
    for (cron, problem) in cases {
        assert_eq!(cron_problem(cron), problem, "{cron}");
    }
}

#[test]
fn the_first_wrong_field_is_named() {
    assert_eq!(cron_problem("61 25 * * *"), Some(CronProblem::Minute));
}

#[test]
fn every_problem_has_its_english_text() {
    let mut keys: Vec<&str> = CronProblem::ALL
        .iter()
        .map(|problem| problem.key())
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "count", "day", "hour", "minute", "month", "never", "weekday"
        ]
    );
    assert!(
        CronProblem::ALL
            .iter()
            .all(|problem| problem.english().ends_with('.'))
    );
}
