//! A failed fire tells the owner: one notice per failure, a pause notice on
//! the failure that paused the schedule, both about the schedule itself and
//! addressed to its owner only; a failed session a fire started is told the
//! same way.

use chrono::Utc;
use systemprompt_agent_runs::schedules::{
    FailedFire, SCHEDULE_FAILED_KIND, SCHEDULE_FINISHED_KIND, SCHEDULE_PAUSED_KIND, ScheduleRow,
    failure_event, finished_event,
};
use systemprompt_identifiers::{AgentName, ScheduledJobId, UserId};
use systemprompt_models::notifications::{Attention, SCHEDULE_SUBJECT};

fn row() -> ScheduleRow {
    ScheduleRow {
        id: ScheduledJobId::generate(),
        user_id: UserId::new("schedule-owner"),
        name: "Nightly triage".to_owned(),
        agent_name: AgentName::new("triage"),
        prompt: "Triage the inbox".to_owned(),
        workspace: serde_json::Value::Null,
        cron: Some("0 2 * * *".to_owned()),
        time_zone: None,
        model: None,
        pause_reason: None,
        failures: 0,
        next_fire_at: None,
        last_fired_at: None,
        created_at: Utc::now(),
    }
}

#[test]
fn a_failed_fire_is_a_notice_to_the_owner_about_the_schedule() {
    let row = row();
    let event = failure_event(
        &row,
        FailedFire::Failed { failures: 1 },
        "the Remote mode is unavailable",
        Utc::now(),
    )
    .expect("the kind is valid");
    assert_eq!(event.kind.as_str(), SCHEDULE_FAILED_KIND);
    assert!(event.actor_is_system);
    assert_eq!(event.subjects.len(), 1);
    assert_eq!(event.subjects[0].kind, SCHEDULE_SUBJECT);
    assert_eq!(event.subjects[0].id, row.id.as_str());
    assert_eq!(event.direct_recipients.len(), 1);
    assert_eq!(event.direct_recipients[0].user, row.user_id);
    assert_eq!(event.direct_recipients[0].attention, Some(Attention::Human));
    assert!(
        event
            .body
            .as_deref()
            .is_some_and(|body| body.contains("the Remote mode is unavailable")),
        "the notice says why the fire started nothing"
    );
}

#[test]
fn the_pausing_failure_says_the_schedule_is_paused() {
    let event = failure_event(
        &row(),
        FailedFire::Paused { failures: 3 },
        "the Remote mode is unavailable",
        Utc::now(),
    )
    .expect("the kind is valid");
    assert_eq!(event.kind.as_str(), SCHEDULE_PAUSED_KIND);
    assert!(
        event
            .title
            .as_deref()
            .is_some_and(|title| title.contains("paused"))
    );
}

#[test]
fn a_failed_scheduled_session_is_a_failure_notice_to_the_owner() {
    let row = row();
    let event = failure_event(
        &row,
        FailedFire::SessionFailed,
        "the session's role ended before it finished",
        Utc::now(),
    )
    .expect("an event");

    assert_eq!(event.kind.as_str(), SCHEDULE_FAILED_KIND);
    assert_eq!(event.subjects[0].kind, SCHEDULE_SUBJECT);
    assert_eq!(event.subjects[0].id, row.id.as_str());
    assert!(
        event
            .body
            .as_deref()
            .is_some_and(|body| body.contains("role ended before it finished")),
        "{event:?}"
    );
}

#[test]
fn a_fire_refused_for_the_agent_says_the_schedule_is_paused_and_why() {
    let row = row();
    let event = failure_event(
        &row,
        FailedFire::NotPermitted,
        "the schedule's owner may not run agent triage",
        Utc::now(),
    )
    .expect("the kind is valid");
    assert_eq!(event.kind.as_str(), SCHEDULE_PAUSED_KIND);
    assert_eq!(event.direct_recipients.len(), 1);
    assert_eq!(event.direct_recipients[0].user, row.user_id);
    assert!(
        event
            .body
            .as_deref()
            .is_some_and(|body| body.contains("may no longer run agent triage")),
        "{:?}",
        event.body
    );
}

#[test]
fn a_finished_run_is_an_inbox_only_notice_to_the_owner_about_the_schedule() {
    let row = row();
    let event = finished_event(&row, Utc::now()).expect("the kind is valid");
    assert_eq!(event.kind.as_str(), SCHEDULE_FINISHED_KIND);
    assert!(event.actor_is_system);
    assert_eq!(event.subjects.len(), 1);
    assert_eq!(event.subjects[0].kind, SCHEDULE_SUBJECT);
    assert_eq!(event.subjects[0].id, row.id.as_str());
    assert_eq!(event.direct_recipients.len(), 1);
    assert_eq!(event.direct_recipients[0].user, row.user_id);
    assert_eq!(event.direct_recipients[0].attention, Some(Attention::Agent));
    assert_eq!(event.sender_attention, Some(Attention::Agent));
    assert!(
        event
            .title
            .as_deref()
            .is_some_and(|title| title.contains("Nightly triage")),
        "{:?}",
        event.title
    );
}
