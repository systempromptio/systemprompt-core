//! The runs surface's reasons: why a `Remote` start is unavailable, which
//! schedule a refused change was for, and a dropped stream reported as
//! reconnecting before it resumes.

use systemprompt_harness::client::core::{StreamEnd, StreamPhase};
use systemprompt_harness::client::runs::{
    Run, RunList, RunListAction, ScheduleChange, Schedules, SchedulesAction,
};
use systemprompt_identifiers::{ScheduledJobId, TaskId};
use systemprompt_models::agui::AgUiEventBuilder;
use systemprompt_models::sessions::{
    ExecutionMode, InstanceModePolicy, ModeAvailability, ModeUnavailable, SessionState, TurnIndex,
};
use systemprompt_scripted_instance::{ScriptedInstance, SessionScript};

use crate::fixture::{Recorder, signed_in, summary, until};

#[tokio::test]
async fn a_remote_start_the_instance_disables_says_why() {
    let instance = ScriptedInstance::builder()
        .mode_policy(InstanceModePolicy::try_new([ExecutionMode::Sandboxed]).unwrap())
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let list = RunList::new(&phone.context).unwrap();

    list.act(RunListAction::Refresh).await;

    assert_eq!(
        list.state().start_availability,
        Some(ModeAvailability::Unavailable {
            reason: ModeUnavailable::DisabledByInstance
        })
    );
}

#[tokio::test]
async fn a_refused_schedule_change_names_its_schedule() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let schedules = Schedules::new(&phone.context).unwrap();
    let missing = ScheduledJobId::generate();

    schedules.act(SchedulesAction::Pause(missing.clone())).await;

    assert!(matches!(
        schedules.state().last_change,
        Some(ScheduleChange::Refused { schedule: Some(ref id), .. }) if *id == missing
    ));
}

#[tokio::test]
async fn a_dropped_stream_reports_reconnecting_then_resumes() {
    let held = summary(ExecutionMode::Remote, SessionState::Running, 1);
    let context_id = held.context_id.clone();
    let script = SessionScript::new(held)
        .event(TurnIndex(0), AgUiEventBuilder::step_started("plan"))
        .event(TurnIndex(0), AgUiEventBuilder::step_started("edit"))
        .event(
            TurnIndex(0),
            AgUiEventBuilder::run_finished(context_id.clone(), TaskId::generate(), None),
        )
        .drop_after(1)
        .reconnect_delay_ms(300);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;

    let run = Run::open(&phone.context, context_id).await.unwrap();
    let recorder = Recorder::of(run.cell());
    let reconnecting = until(run.cell(), |state| {
        matches!(state.stream, StreamPhase::Reconnecting { .. })
    })
    .await;
    let ended = until(run.cell(), |state| {
        matches!(state.stream, StreamPhase::Ended(_))
    })
    .await;

    assert_eq!(
        reconnecting.stream,
        StreamPhase::Reconnecting { attempt: 1 }
    );
    assert_eq!(reconnecting.events.len(), 1);
    assert_eq!(ended.stream, StreamPhase::Ended(StreamEnd::Finished));
    assert_eq!(
        ended.events.len(),
        3,
        "the resumed stream passes each event once"
    );
    let after: Vec<_> = recorder
        .states()
        .into_iter()
        .map(|state| state.stream)
        .skip_while(|stream| !matches!(stream, StreamPhase::Reconnecting { .. }))
        .collect();
    assert!(
        after.contains(&StreamPhase::Live),
        "an event after the reconnect is live"
    );
}
