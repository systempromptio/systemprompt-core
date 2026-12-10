//! The runs surfaces: the list reported through its change callback, a run
//! followed to its end with its outputs, its stream closed in the
//! background, and a start sent once.

use std::sync::Arc;

use serde_json::json;
use systemprompt_identifiers::{AiToolCallId, ContextId, MessageId, TaskId};
use systemprompt_mobile::{
    FeaturePhase, MobileError, RunDetailSnapshot, RunListListener, RunListSnapshot, RunStart,
    StreamPhase,
};
use systemprompt_models::agui::{AgUiEvent, AgUiEventBuilder, MessageRole};
use systemprompt_models::sessions::{
    RepositoryCheckout, SessionState, StartRemoteSessionRequest, TurnIndex, WorkspaceSource,
};
use systemprompt_scripted_instance::{ScriptedInstance, SessionScript};

use crate::fixture::{Seen, agent, signed_in, summary, until};

impl RunListListener for Seen<RunListSnapshot> {
    fn changed(&self, state: RunListSnapshot) {
        self.push(state);
    }
}

fn finishing(context_id: &ContextId) -> Vec<AgUiEvent> {
    let message = MessageId::generate();
    let call = AiToolCallId::new("call-1");
    vec![
        AgUiEventBuilder::step_started("plan"),
        AgUiEventBuilder::tool_call_start(call.clone(), "edit".to_owned(), None),
        AgUiEventBuilder::tool_call_end(call.clone()),
        AgUiEventBuilder::tool_call_result(message.clone(), call, json!({"ok": true})),
        AgUiEventBuilder::text_message_start(message.clone(), MessageRole::Assistant),
        AgUiEventBuilder::text_message_content(message.clone(), "Done"),
        AgUiEventBuilder::text_message_end(message),
        AgUiEventBuilder::run_finished(context_id.clone(), TaskId::generate(), None),
    ]
}

fn script(hold_open: bool) -> (ContextId, SessionScript) {
    let state = if hold_open {
        SessionState::Running
    } else {
        SessionState::Released
    };
    let held = summary(state, 1);
    let context_id = held.context_id.clone();
    let mut script = SessionScript::new(held);
    let events = finishing(&context_id);
    let kept = if hold_open {
        events.len() - 1
    } else {
        events.len()
    };
    for event in events.into_iter().take(kept) {
        script = script.event(TurnIndex(0), event);
    }
    if hold_open {
        script = script.hold_open();
    }
    (context_id, script)
}

#[tokio::test]
async fn the_run_list_reports_its_runs_through_its_change_callback() {
    let (context_id, script) = script(false);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let list = phone.app.runs().unwrap().list().unwrap();
    let seen: Arc<Seen<RunListSnapshot>> = Seen::new();
    let watch = list.watch(Arc::clone(&seen) as _).await.unwrap();

    list.refresh().await.unwrap();

    let states = seen.all();
    assert_eq!(
        states.first().map(|state| &state.phase),
        Some(&FeaturePhase::Loading)
    );
    let last = states.last().unwrap();
    assert_eq!(last.phase, FeaturePhase::Content);
    assert_eq!(last.runs.len(), 1);
    assert_eq!(last.runs[0].context_id, context_id);
    assert!(last.refreshed_at.is_some());
    assert_eq!(&list.state(), last);

    watch.cancel();
    list.refresh().await.unwrap();
    assert_eq!(
        seen.all().len(),
        states.len(),
        "a cancelled watch is told nothing"
    );
}

#[tokio::test]
async fn a_run_is_followed_to_its_end_with_its_events_and_outputs() {
    let (context_id, script) = script(false);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let run = phone
        .app
        .runs()
        .unwrap()
        .open(context_id.clone())
        .await
        .unwrap();

    let done: RunDetailSnapshot = until(
        || run.state(),
        |state| state.stream == StreamPhase::Finished,
    )
    .await;

    assert_eq!(done.context_id, context_id);
    assert_eq!(done.events.len(), 8);
    assert!(done.events.windows(2).all(|pair| pair[0].seq < pair[1].seq));
    assert_eq!(done.outputs.len(), 1);
    assert!(done.outputs[0].body.contains("TOOL_CALL_RESULT"));
    assert!(done.summary.is_some());
}

#[tokio::test]
async fn a_finished_run_whose_log_has_no_terminal_event_is_followed_to_its_end() {
    let held = summary(SessionState::Completed, 1);
    let context_id = held.context_id.clone();
    let script = SessionScript::new(held)
        .event(TurnIndex(0), AgUiEventBuilder::step_started("plan"))
        .event(TurnIndex(0), AgUiEventBuilder::step_finished("plan"));
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let run = phone
        .app
        .runs()
        .unwrap()
        .open(context_id.clone())
        .await
        .unwrap();

    let done = until(
        || run.state(),
        |state| {
            matches!(
                state.stream,
                StreamPhase::Finished | StreamPhase::Failed { .. }
            )
        },
    )
    .await;

    assert_eq!(done.stream, StreamPhase::Finished);
    assert_eq!(done.events.len(), 2);
}

#[tokio::test]
async fn a_run_stream_pauses_in_the_background_and_resumes_in_the_foreground() {
    let (context_id, script) = script(true);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let run = phone.app.runs().unwrap().open(context_id).await.unwrap();
    until(
        || run.state(),
        |state| state.stream == StreamPhase::Live && state.events.len() == 7,
    )
    .await;

    phone.app.background();
    until(|| run.state(), |state| state.stream == StreamPhase::Paused).await;
    phone.app.foreground();
    let resumed = until(|| run.state(), |state| state.stream != StreamPhase::Paused).await;

    assert_eq!(resumed.stream, StreamPhase::Connecting);
    let seqs: Vec<u64> = resumed.events.iter().map(|event| event.seq).collect();
    assert_eq!(
        seqs,
        (0..7).collect::<Vec<_>>(),
        "a resumed stream repeats nothing"
    );
}

#[tokio::test]
async fn a_start_is_sent_once_and_reported() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let list = phone.app.runs().unwrap().list().unwrap();
    let request = StartRemoteSessionRequest {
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
    };

    let (first, second) = tokio::join!(list.start(request.clone()), list.start(request));
    first.unwrap();
    second.unwrap();

    let state = list.state();
    assert!(!state.starting);
    assert!(matches!(state.started, Some(RunStart::Started { .. })));
}

#[tokio::test]
async fn a_repository_address_with_credentials_is_refused() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let list = phone.app.runs().unwrap().list().unwrap();

    let refused = list
        .start(StartRemoteSessionRequest {
            model: None,
            effort: None,
            approval: None,
            message_id: MessageId::generate(),
            agent: Some(agent()),
            resume_agent: None,
            prompt: "Tidy the docs".to_owned(),
            workspace: WorkspaceSource::RepositoryCheckout(RepositoryCheckout {
                repository: "https://user:token@git.example.test/repo.git".to_owned(),
                git_ref: "main".to_owned(),
            }),
            context: Vec::new(),
            activate: Vec::new(),
        })
        .await;

    assert_eq!(refused, Err(MobileError::InvalidAddress));
    assert!(!list.state().starting);
}

#[tokio::test]
async fn a_run_opened_in_the_background_reports_paused_until_the_foreground() {
    let (context_id, script) = script(true);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    phone.app.background();

    let run = phone.app.runs().unwrap().open(context_id).await.unwrap();
    let waiting = until(|| run.state(), |state| state.stream == StreamPhase::Paused).await;
    phone.app.foreground();
    let live = until(|| run.state(), |state| state.stream == StreamPhase::Live).await;

    assert!(waiting.events.is_empty());
    assert!(!live.events.is_empty());
}
