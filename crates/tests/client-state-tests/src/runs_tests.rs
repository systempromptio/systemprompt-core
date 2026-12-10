//! Scenarios 8 to 10, 16, 17 and 28: a run queued and watched to its end,
//! the filtered and paged list, cancelling, the stream closed in the
//! background and resumed in the foreground, and a schedule that fires.

use serde_json::json;
use systemprompt_harness::client::core::{Phase, StreamEnd, StreamPhase};
use systemprompt_harness::client::runs::{
    Run, RunAction, RunFilter, RunList, RunListAction, RunState, ScheduleChange, Schedules,
    SchedulesAction, Started,
};
use systemprompt_identifiers::{AiToolCallId, ContextId, MessageId, TaskId, UserId};
use systemprompt_models::agui::{
    AgUiEvent, AgUiEventBuilder, MessageRole, MessagesSnapshotPayload,
};
use systemprompt_models::notifications::{CollapseKey, PushCategory};
use systemprompt_models::sessions::{
    ClientControl, CreateScheduleRequest, ExecutionMode, ModeAvailability, ScheduleCadence,
    ScheduleState, SessionState, StartRemoteSessionRequest, TurnIndex, WorkspaceSource,
};
use systemprompt_scripted_instance::{Route, ScriptedInstance, SessionScript, TestUser};

use crate::fixture::{Recorder, agent, notification, requests_on, signed_in, summary, until};

fn finishing(context_id: &ContextId) -> Vec<systemprompt_models::agui::AgUiEvent> {
    let message = MessageId::generate();
    let call = AiToolCallId::new("call-1");
    vec![
        AgUiEventBuilder::step_started("plan"),
        AgUiEventBuilder::tool_call_start(call.clone(), "edit".to_owned(), None),
        AgUiEventBuilder::tool_call_args(call.clone(), "{\"path\":\"README.md\"}"),
        AgUiEventBuilder::tool_call_end(call.clone()),
        AgUiEventBuilder::tool_call_result(message.clone(), call, json!({"ok": true})),
        AgUiEventBuilder::text_message_start(message.clone(), MessageRole::Assistant),
        AgUiEventBuilder::text_message_content(message.clone(), "Done"),
        AgUiEventBuilder::text_message_end(message),
        AgUiEventBuilder::run_finished(context_id.clone(), TaskId::generate(), None),
    ]
}

fn script(
    state: SessionState,
    drop_after: Option<usize>,
    hold_open: bool,
) -> (ContextId, SessionScript) {
    let held = summary(ExecutionMode::Remote, state, 1);
    let context_id = held.context_id.clone();
    let mut script = SessionScript::new(held);
    for event in finishing(&context_id) {
        script = script.event(TurnIndex(0), event);
    }
    if let Some(events) = drop_after {
        script = script.drop_after(events);
    }
    if hold_open {
        script = script.hold_open();
    }
    (context_id, script)
}

fn request() -> StartRemoteSessionRequest {
    StartRemoteSessionRequest {
        model: None,
        effort: None,
        approval: None,
        message_id: MessageId::generate(),
        agent: Some(agent()),
        resume_agent: None,
        prompt: "Tidy the docs".to_owned(),
        workspace: WorkspaceSource::None,
        context: Vec::new(),
        activate: Vec::new(),
    }
}

#[tokio::test]
async fn scenario_08_a_run_is_queued_once_and_watched_to_its_end() {
    let (context_id, script) = script(SessionState::Released, None, false);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let list = RunList::new(&phone.context).unwrap();

    tokio::join!(
        list.act(RunListAction::Start(request())),
        list.act(RunListAction::Start(request()))
    );
    let started = list.state().started;
    let run = Run::open(&phone.context, context_id.clone()).await.unwrap();
    let recorder = Recorder::of(run.cell());
    let ended = until(run.cell(), |state| {
        matches!(state.stream, StreamPhase::Ended(_))
    })
    .await;

    assert!(
        matches!(started, Some(Started::Started(response)) if response.mode == ExecutionMode::Remote)
    );
    let starts = requests_on(&instance, Route::Sessions)
        .into_iter()
        .filter(|record| record.method == "POST")
        .count();
    assert_eq!(starts, 1, "the start is queued once");
    assert_eq!(ended.stream, StreamPhase::Ended(StreamEnd::Finished));
    let seqs: Vec<u64> = ended.events.iter().map(|event| event.seq.0).collect();
    assert_eq!(seqs, (0..9).collect::<Vec<_>>());
    assert_eq!(ended.outputs.len(), 1);
    assert_eq!(ended.outputs[0].seq.0, 4);
    recorder.assert_passes(&[("ended", &|s: &RunState| {
        matches!(s.stream, StreamPhase::Ended(StreamEnd::Finished))
    })]);
}

#[tokio::test]
async fn scenario_09_runs_are_listed_under_a_filter_page_by_page() {
    let mut builder = ScriptedInstance::builder();
    for age in 0..30 {
        builder = builder.session(SessionScript::new(summary(
            ExecutionMode::Remote,
            SessionState::Running,
            age,
        )));
    }
    let instance = builder
        .session(SessionScript::new(summary(
            ExecutionMode::Remote,
            SessionState::Completed,
            0,
        )))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let list = RunList::new(&phone.context).unwrap();

    list.act(RunListAction::SetFilter(RunFilter {
        states: vec![SessionState::Running],
        modes: vec![ExecutionMode::Remote],
        schedule: None,
        origin: None,
    }))
    .await;
    let first = list.state();
    list.act(RunListAction::NextPage).await;
    let second = list.state();

    assert_eq!(first.phase, Phase::Content);
    assert_eq!(first.runs.len(), 25);
    assert!(first.next_cursor.is_some());
    assert_eq!(second.runs.len(), 30);
    assert_eq!(second.next_cursor, None);
    assert!(
        second
            .runs
            .iter()
            .all(|run| run.state == SessionState::Running)
    );
    assert_eq!(first.start_availability, Some(ModeAvailability::Available));
    let listed: Vec<_> = requests_on(&instance, Route::Sessions)
        .into_iter()
        .filter(|record| {
            record.method == "GET"
                && record
                    .query
                    .as_deref()
                    .is_some_and(|q| q.contains("states=running"))
        })
        .collect();
    assert_eq!(listed.len(), 2);
}

#[tokio::test]
async fn a_remote_run_shows_its_transcript_when_its_stream_carried_no_text() {
    let held = summary(ExecutionMode::Remote, SessionState::Completed, 1);
    let context_id = held.context_id.clone();
    let snapshot = AgUiEvent::MessagesSnapshot {
        timestamp: chrono::Utc::now(),
        payload: MessagesSnapshotPayload {
            messages: vec![
                json!({ "id": "m-1", "role": "assistant", "content": "I will list the workspace." }),
                json!({ "id": "m-2", "role": "assistant", "toolCalls": [
                    { "id": "call-1", "type": "function", "function": { "name": "bash", "arguments": "{}" } }
                ] }),
                json!({ "id": "m-3", "role": "tool", "content": "README.md", "toolCallId": "call-1" }),
            ],
        },
    };
    let script = SessionScript::new(held)
        .event(TurnIndex(0), snapshot)
        .event(
            TurnIndex(0),
            AgUiEventBuilder::run_finished(context_id.clone(), TaskId::generate(), None),
        );
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let run = Run::open(&phone.context, context_id).await.unwrap();
    let shown = until(run.cell(), |state| {
        state
            .events
            .iter()
            .any(|event| matches!(event.agui(), AgUiEvent::TextMessageContent { .. }))
    })
    .await;

    let texts: Vec<String> = shown
        .events
        .iter()
        .filter_map(|event| match event.agui() {
            AgUiEvent::TextMessageContent { payload, .. } => Some(payload.delta.clone()),
            AgUiEvent::ToolCallStart { payload, .. } => Some(payload.tool_call_name.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["I will list the workspace.", "bash"]);
}

#[tokio::test]
async fn a_remote_run_of_two_turns_shows_each_message_once() {
    let held = summary(ExecutionMode::Remote, SessionState::Completed, 2);
    let context_id = held.context_id.clone();
    let told = MessageId::new("m-1");
    let snapshot = AgUiEvent::MessagesSnapshot {
        timestamp: chrono::Utc::now(),
        payload: MessagesSnapshotPayload {
            messages: vec![
                json!({ "id": "m-1", "role": "assistant", "content": "The first turn said this." }),
                json!({ "id": "m-2", "role": "assistant", "content": "The second turn said this." }),
            ],
        },
    };
    let first_turn = [
        AgUiEventBuilder::text_message_start(told.clone(), MessageRole::Assistant),
        AgUiEventBuilder::text_message_content(told.clone(), "The first turn said this."),
        AgUiEventBuilder::text_message_end(told),
        AgUiEventBuilder::run_finished(context_id.clone(), TaskId::generate(), None),
    ];
    let mut script = SessionScript::new(held);
    for event in first_turn {
        script = script.event(TurnIndex(0), event);
    }
    let script = script.event(TurnIndex(1), snapshot).event(
        TurnIndex(1),
        AgUiEventBuilder::run_finished(context_id.clone(), TaskId::generate(), None),
    );
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let run = Run::open(&phone.context, context_id).await.unwrap();
    let shown = until(run.cell(), |state| {
        state
            .events
            .iter()
            .filter(|event| matches!(event.agui(), AgUiEvent::TextMessageContent { .. }))
            .count()
            >= 2
    })
    .await;

    let texts: Vec<(String, u32)> = shown
        .events
        .iter()
        .filter_map(|event| match event.agui() {
            AgUiEvent::TextMessageContent { payload, .. } => {
                Some((payload.delta.clone(), event.turn.0))
            },
            _ => None,
        })
        .collect();
    assert_eq!(
        texts,
        [
            ("The first turn said this.".to_owned(), 0),
            ("The second turn said this.".to_owned(), 1),
        ],
        "the stream reads both turns, so the read-back sits in the last turn"
    );
}

#[tokio::test]
async fn scenario_10_a_cancel_is_sent_once_and_its_effect_observed() {
    let (context_id, script) = script(SessionState::Running, None, true);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let run = Run::open(&phone.context, context_id).await.unwrap();

    tokio::join!(run.act(RunAction::Cancel), run.act(RunAction::Cancel));
    let state = run.state();

    assert_eq!(
        state.summary.map(|summary| summary.state),
        Some(SessionState::Cancelled)
    );
    assert!(!state.cancelling);
    let controls = instance.controls();
    assert_eq!(controls.len(), 1);
    assert_eq!(controls[0].command, ClientControl::Cancel);
}

#[tokio::test]
async fn scenarios_16_and_17_a_stream_is_closed_in_the_background_and_resumed_in_the_foreground() {
    let held = summary(ExecutionMode::Remote, SessionState::Running, 1);
    let context_id = held.context_id.clone();
    let mut open = SessionScript::new(held).hold_open();
    for event in finishing(&context_id).into_iter().take(8) {
        open = open.event(TurnIndex(0), event);
    }
    let user: UserId = TestUser::default().user_id;
    let instance = ScriptedInstance::builder()
        .session(open)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let run = Run::open(&phone.context, context_id).await.unwrap();
    until(run.cell(), |state| state.events.len() == 8).await;
    for _ in 0..100 {
        if instance.open_streams() > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let key = CollapseKey::try_new("run-1").unwrap();

    let foreground = instance.raise(notification(&user), PushCategory::Notification, key.clone());
    phone.fakes.lifecycle.background();
    let paused = until(run.cell(), |state| state.stream == StreamPhase::Paused).await;
    for _ in 0..100 {
        if instance.open_streams() == 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let background = instance.raise(notification(&user), PushCategory::Notification, key);
    phone.fakes.lifecycle.foreground();
    let resumed_state = until(run.cell(), |state| state.stream == StreamPhase::Connecting).await;
    for _ in 0..100 {
        if instance.open_streams() > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let ended = run.state();

    assert!(
        foreground.is_none(),
        "delivered in the app; no push recorded"
    );
    assert_eq!(paused.stream, StreamPhase::Paused);
    let push = background.expect("a push is recorded in the background");
    assert_eq!(instance.pushes(), vec![push]);
    let seqs: Vec<u64> = ended.events.iter().map(|event| event.seq.0).collect();
    assert_eq!(seqs, (0..8).collect::<Vec<_>>(), "no duplicate, no gap");
    assert_eq!(resumed_state.cursor.map(|cursor| cursor.0), Some(7));
    let resumed = requests_on(&instance, Route::Sessions)
        .into_iter()
        .filter(|record| record.headers.contains_key("last-event-id"))
        .count();
    assert!(resumed >= 1, "the stream resumed from its cursor");
}

#[tokio::test]
async fn scenario_28_a_schedule_is_created_paused_and_run_now_and_its_run_appears() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let schedules = Schedules::new(&phone.context).unwrap();
    let list = RunList::new(&phone.context).unwrap();

    schedules
        .act(SchedulesAction::Create(CreateScheduleRequest {
            name: "Nightly triage".to_owned(),
            agent: agent(),
            prompt: "Triage the inbox".to_owned(),
            workspace: WorkspaceSource::None,
            cadence: Some(ScheduleCadence {
                cron: "0 2 * * *".to_owned(),
                time_zone: None,
            }),
            model: None,
        }))
        .await;
    let id = schedules.state().schedules[0].id.clone();
    schedules.act(SchedulesAction::Pause(id.clone())).await;
    let paused = schedules.state();
    schedules.act(SchedulesAction::RunNow(id.clone())).await;
    let fired = schedules.state();
    list.act(RunListAction::Refresh).await;

    assert!(matches!(
        paused.schedules[0].state,
        ScheduleState::Paused { .. }
    ));
    let Some(ScheduleChange::Fired { schedule, run }) = fired.last_change else {
        panic!("expected the schedule to fire: {fired:?}");
    };
    assert_eq!(schedule, id);
    assert_eq!(run.mode, ExecutionMode::Remote);
    assert!(
        list.state()
            .runs
            .iter()
            .any(|listed| listed.context_id == run.context_id
                && listed.mode == ExecutionMode::Remote)
    );
    assert_eq!(instance.schedules().len(), 1);
}
