//! The schedules page model: each schedule's line, a change in flight, a
//! create in flight, the last change's note and the page's phase.

use chrono::{TimeZone, Utc};
use systemprompt_identifiers::{AgentName, ContextId, ScheduledJobId};
use systemprompt_models::session::phase::Phase;
use systemprompt_models::sessions::{
    ScheduleCadence, SchedulePauseReason, ScheduleState, ScheduleSummary, WorkspaceSource,
};
use systemprompt_screens::schedules::{ScheduleLine, ScheduleNote, SchedulesView};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Unreachable;

fn summary(name: &str, state: ScheduleState) -> ScheduleSummary {
    ScheduleSummary {
        id: ScheduledJobId::generate(),
        name: name.to_owned(),
        agent: AgentName::new("developer_agent"),
        workspace: WorkspaceSource::None,
        cadence: Some(ScheduleCadence {
            cron: "0 9 * * 1".to_owned(),
            time_zone: None,
        }),
        model: None,
        state,
        next_fire_at: Some(Utc.with_ymd_and_hms(2026, 12, 7, 9, 0, 0).unwrap()),
        last_fired_at: None,
        consecutive_failures: 0,
        created_at: Utc.with_ymd_and_hms(2026, 11, 1, 9, 0, 0).unwrap(),
    }
}

#[test]
fn each_schedule_reads_as_a_line_with_its_pause_and_change() {
    let nightly = summary("nightly", ScheduleState::Active);
    let weekly = summary(
        "weekly",
        ScheduleState::Paused {
            reason: SchedulePauseReason::RepeatedFailure,
        },
    );
    let changing = vec![Some(weekly.id.clone())];

    let view = SchedulesView::<Unreachable>::of(
        Phase::Content,
        &[nightly.clone(), weekly.clone()],
        &changing,
        None,
        None,
    );

    assert_eq!(
        view.schedules,
        vec![
            ScheduleLine {
                id: nightly.id.clone(),
                name: "nightly".to_owned(),
                agent: AgentName::new("developer_agent"),
                cron: Some("0 9 * * 1".to_owned()),
                paused: None,
                next_fire_at: nightly.next_fire_at,
                last_fired_at: None,
                changing: false,
            },
            ScheduleLine {
                id: weekly.id.clone(),
                name: "weekly".to_owned(),
                agent: AgentName::new("developer_agent"),
                cron: Some("0 9 * * 1".to_owned()),
                paused: Some(SchedulePauseReason::RepeatedFailure),
                next_fire_at: weekly.next_fire_at,
                last_fired_at: None,
                changing: true,
            },
        ]
    );
    assert!(!view.creating);
}

#[test]
fn a_create_in_flight_and_an_empty_page() {
    let view = SchedulesView::<Unreachable>::of(Phase::Empty, &[], &[None], None, None);

    assert!(view.creating);
    assert!(view.schedules.is_empty());
    assert_eq!(view.phase, Phase::Empty);
}

#[test]
fn a_note_names_its_schedule_or_falls_back_to_the_id() {
    let nightly = summary("nightly", ScheduleState::Active);
    let gone = ScheduledJobId::generate();
    let fired = SchedulesView::<Unreachable>::of(
        Phase::Content,
        std::slice::from_ref(&nightly),
        &[],
        Some(ScheduleNote::Fired {
            schedule: nightly.id.clone(),
            run: ContextId::generate(),
        }),
        None,
    );

    assert_eq!(fired.name_of(&nightly.id), "nightly");
    assert_eq!(fired.name_of(&gone), gone.as_str());
}

#[test]
fn a_failed_refresh_after_a_list_is_stale_and_a_refusal_keeps_its_fault() {
    let since = Utc.with_ymd_and_hms(2026, 12, 1, 8, 0, 0).unwrap();
    let view = SchedulesView::of(
        Phase::Stale {
            since,
            fault: Unreachable,
        },
        &[summary("nightly", ScheduleState::Active)],
        &[],
        Some(ScheduleNote::Refused {
            schedule: None,
            fault: Unreachable,
        }),
        Some(since),
    );

    assert_eq!(
        view.phase,
        Phase::Stale {
            since,
            fault: Unreachable
        }
    );
    assert_eq!(
        view.note,
        Some(ScheduleNote::Refused {
            schedule: None,
            fault: Unreachable
        })
    );
    assert_eq!(view.refreshed_at, Some(since));
}

#[test]
fn a_schedule_without_a_cadence_reads_as_a_line_with_no_cron() {
    let manual = ScheduleSummary {
        cadence: None,
        next_fire_at: None,
        ..summary("on demand", ScheduleState::Active)
    };

    let line = ScheduleLine::of(&manual, &[]);

    assert_eq!(line.cron, None);
    assert_eq!(line.next_fire_at, None);
}
