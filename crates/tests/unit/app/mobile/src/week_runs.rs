//! `week_runs_of`: scheduled runs inside the seven-day window grouped by
//! the schedule that started them, in start order, keeping each run's
//! session state; runs outside the window and sessions no schedule started
//! are left out.

use chrono::{DateTime, Duration, TimeZone, Utc};
use systemprompt_identifiers::{AgentName, ContextId, DeviceId, ScheduledJobId};
use systemprompt_mobile::week_runs_of;
use systemprompt_models::sessions::{
    ExecutionMode, SessionProvenance, SessionState, SessionSummary,
};

fn until() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 7, 12, 0, 0).unwrap()
}

fn session(provenance: SessionProvenance, state: SessionState, hours_ago: i64) -> SessionSummary {
    let created_at = until() - Duration::hours(hours_ago);
    SessionSummary {
        context_id: ContextId::generate(),
        title: "run".to_owned(),
        agent: AgentName::new("assistant"),
        mode: ExecutionMode::Remote,
        provenance,
        state,
        pending_approvals: 0,
        archived: false,
        created_at,
        updated_at: created_at + Duration::minutes(5),
    }
}

fn scheduled(id: &ScheduledJobId) -> SessionProvenance {
    SessionProvenance::Schedule {
        schedule_id: id.clone(),
    }
}

#[test]
fn groups_window_runs_by_schedule_in_start_order() {
    let daily = ScheduledJobId::new("daily");
    let weekly = ScheduledJobId::new("weekly");
    let sessions = vec![
        session(scheduled(&daily), SessionState::Running, 1),
        session(scheduled(&weekly), SessionState::Failed, 30),
        session(scheduled(&daily), SessionState::Completed, 25),
        session(scheduled(&daily), SessionState::Completed, 24 * 8),
        session(SessionProvenance::Instance, SessionState::Completed, 2),
        session(
            SessionProvenance::Device {
                device_id: DeviceId::try_new("device").expect("device id"),
            },
            SessionState::Completed,
            3,
        ),
    ];
    let since = until() - Duration::days(7);

    let week = week_runs_of(&sessions, since, until());

    assert_eq!(week.since, since);
    assert_eq!(week.until, until());
    assert!(week.complete);
    let names: Vec<&ScheduledJobId> = week.schedules.iter().map(|entry| &entry.schedule).collect();
    assert_eq!(names, vec![&weekly, &daily]);
    let daily_states: Vec<SessionState> =
        week.schedules[1].runs.iter().map(|run| run.state).collect();
    assert_eq!(
        daily_states,
        vec![SessionState::Completed, SessionState::Running]
    );
    assert_eq!(
        week.schedules[1].runs[0].started_at,
        until() - Duration::hours(25)
    );
    assert_eq!(week.schedules[0].runs[0].state, SessionState::Failed);
}

#[test]
fn empty_when_nothing_ran_in_the_window() {
    let daily = ScheduledJobId::new("daily");
    let sessions = vec![session(
        scheduled(&daily),
        SessionState::Completed,
        24 * 7 + 1,
    )];

    let week = week_runs_of(&sessions, until() - Duration::days(7), until());

    assert!(week.schedules.is_empty());
}
