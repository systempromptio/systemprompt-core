//! The sources read's pure parts: the week a count falls in, the empty weeks
//! filled in, how a source lands from its auto-confirm rule, and one row per
//! source from the capture profile, fact counts and capture results.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use systemprompt_brain::repository::{EventKindRuns, SourceKindCounts};
use systemprompt_brain::service::{fill_weeks, lands_as, source_views, week_start};
use systemprompt_manifest::profile::{
    AutoConfirm, AutoConfirmPolicy, BrainCaptureProfile, CaptureSource,
};
use systemprompt_models::brain::views::{SourceLanding, SourceWeek};

fn at(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .expect("instant")
        .with_timezone(&Utc)
}

#[test]
fn a_week_starts_on_monday_at_midnight_utc() {
    assert_eq!(
        week_start(at("2026-12-10T15:30:00Z")),
        at("2026-12-07T00:00:00Z")
    );
    assert_eq!(
        week_start(at("2026-12-07T00:00:00Z")),
        at("2026-12-07T00:00:00Z")
    );
}

#[test]
fn weeks_with_no_facts_are_filled_with_zeros() {
    let first = NaiveDate::from_ymd_opt(2026, 11, 23).expect("date");
    let counted = SourceWeek {
        start: first + Duration::weeks(1),
        entered: 2,
        document: 1,
        feed: 0,
        agent: 4,
    };
    let weeks = fill_weeks(first, 3, &[counted]);
    assert_eq!(weeks.len(), 3);
    assert_eq!(weeks[0].start, first);
    assert_eq!(weeks[0].entered, 0);
    assert_eq!(weeks[1], counted);
    assert_eq!(weeks[2].start, first + Duration::weeks(2));
}

#[test]
fn only_always_lands_confirmed() {
    assert_eq!(lands_as(AutoConfirm::Always), SourceLanding::Confirmed);
    assert_eq!(lands_as(AutoConfirm::Never), SourceLanding::Proposal);
    assert_eq!(
        lands_as(AutoConfirm::ProjectPolicy),
        SourceLanding::Proposal
    );
}

fn capture() -> BrainCaptureProfile {
    let mut capture: BrainCaptureProfile = serde_yaml::from_str("{}").expect("profile");
    capture.sources = vec![CaptureSource::Document, CaptureSource::Entered];
    capture.auto_confirm = AutoConfirmPolicy {
        document: AutoConfirm::Never,
        others: AutoConfirm::Always,
    };
    capture
}

#[test]
fn each_source_reads_its_switch_landing_counts_and_runs() {
    let ran = at("2026-12-07T09:00:00Z");
    let kinds = vec![
        SourceKindCounts {
            source_kind: "document".to_owned(),
            added: 10,
            added_week: 4,
            confirmed: 5,
            last_added: Some(at("2026-12-06T09:00:00Z")),
        },
        SourceKindCounts {
            source_kind: "external".to_owned(),
            added: 2,
            added_week: 2,
            confirmed: 2,
            last_added: None,
        },
    ];
    let runs = vec![EventKindRuns {
        event_kind: "document.revision.landed".to_owned(),
        last_finished: Some(ran),
        failed_week: 1,
    }];
    let views = source_views(&capture(), &kinds, &runs);
    let ids: Vec<&str> = views.iter().map(|view| view.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "document", "comment", "entered", "session", "external", "run"
        ]
    );
    let document = &views[0];
    assert!(document.enabled);
    assert_eq!(document.lands_as, SourceLanding::Proposal);
    assert_eq!(document.added, 4);
    assert!((document.confirmed_rate - 0.5).abs() < 1e-9);
    assert_eq!(document.last_run, Some(ran));
    assert_eq!(document.failed, 1);
    assert!(!views[1].enabled);
    assert_eq!(views[2].lands_as, SourceLanding::Confirmed);
    assert!(!views[3].enabled);
    assert!(views[4].enabled);
    assert_eq!(views[4].added, 2);
}
