//! The session stream: read across the session's turns to the server's end
//! frame, resumed after a drop with no duplicate and no gap, and a refused
//! credential surfaced once.

use std::time::Duration;

use futures::StreamExt;
use systemprompt_client::{PhoneError, StreamPolicy};
use systemprompt_identifiers::{ContextId, MessageId, TaskId};
use systemprompt_models::agui::{AgUiEvent, AgUiEventBuilder, MessageRole};
use systemprompt_models::sessions::{
    ClientSessionEvent, ExecutionMode, SessionCursor, SessionState, TurnIndex,
};
use systemprompt_scripted_instance::{Route, ScriptedInstance, SessionScript};

use crate::fixture::{requests_on, sign_in, summary};

const LAST_EVENT_ID: &str = "last-event-id";

fn fast() -> StreamPolicy {
    StreamPolicy {
        initial_backoff: Duration::from_millis(5),
        max_backoff: Duration::from_millis(20),
        max_attempts: 3,
    }
}

/// A reply of seven events ending in `RUN_FINISHED`.
fn reply(context_id: &ContextId) -> Vec<AgUiEvent> {
    let message = MessageId::generate();
    vec![
        AgUiEventBuilder::step_started("reply"),
        AgUiEventBuilder::text_message_start(message.clone(), MessageRole::Assistant),
        AgUiEventBuilder::text_message_content(message.clone(), "Tidying "),
        AgUiEventBuilder::text_message_content(message.clone(), "the "),
        AgUiEventBuilder::text_message_content(message.clone(), "docs"),
        AgUiEventBuilder::text_message_end(message),
        AgUiEventBuilder::run_finished(context_id.clone(), TaskId::generate(), None),
    ]
}

fn scripted(drop_after: Option<usize>) -> (ContextId, SessionScript) {
    let held = summary(ExecutionMode::Remote, SessionState::Released, 1);
    let context_id = held.context_id.clone();
    let mut script = SessionScript::new(held);
    for event in reply(&context_id) {
        script = script.event(TurnIndex(0), event);
    }
    if let Some(events) = drop_after {
        script = script.drop_after(events);
    }
    (context_id, script)
}

fn two_turns(state: SessionState, drop_after: Option<usize>) -> (ContextId, SessionScript) {
    let held = summary(ExecutionMode::Remote, state, 1);
    let context_id = held.context_id.clone();
    let mut script = SessionScript::new(held);
    for turn in [TurnIndex(0), TurnIndex(1)] {
        for event in reply(&context_id) {
            script = script.event(turn, event);
        }
    }
    if let Some(events) = drop_after {
        script = script.drop_after(events);
    }
    (context_id, script)
}

fn patient() -> StreamPolicy {
    StreamPolicy {
        initial_backoff: Duration::from_millis(5),
        max_backoff: Duration::from_millis(20),
        max_attempts: 500,
    }
}

fn seqs(events: &[ClientSessionEvent]) -> Vec<u64> {
    events.iter().map(|event| event.seq.0).collect()
}

fn turns(events: &[ClientSessionEvent]) -> Vec<u32> {
    events.iter().map(|event| event.turn.0).collect()
}

fn finished_at(events: &[ClientSessionEvent]) -> Vec<usize> {
    events
        .iter()
        .enumerate()
        .filter(|(_, event)| matches!(event.event.as_agui(), AgUiEvent::RunFinished { .. }))
        .map(|(at, _)| at)
        .collect()
}

#[tokio::test]
async fn a_released_session_is_read_in_order_and_ends_at_the_end_frame() {
    let (context_id, script) = scripted(None);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let stream = client
        .session_stream_with(&context_id, None, fast())
        .unwrap();
    let events: Vec<ClientSessionEvent> = stream.map(Result::unwrap).collect().await;

    assert_eq!(seqs(&events), (0..7).collect::<Vec<_>>());
    assert!(matches!(
        events[6].event.as_agui(),
        AgUiEvent::RunFinished { .. }
    ));
    assert_eq!(requests_on(&instance, Route::Sessions).len(), 1);
}

#[tokio::test]
async fn a_stream_dropped_mid_reply_resumes_with_no_duplicate_and_no_gap() {
    let (context_id, script) = scripted(Some(3));
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let mut stream = client
        .session_stream_with(&context_id, None, fast())
        .unwrap();
    let mut events = Vec::new();
    while let Some(item) = stream.next().await {
        events.push(item.unwrap());
    }

    assert_eq!(seqs(&events), (0..7).collect::<Vec<_>>());
    assert_eq!(stream.cursor(), Some(SessionCursor(6)));
    let connections = requests_on(&instance, Route::Sessions);
    assert_eq!(connections.len(), 2);
    assert!(connections[0].headers.get(LAST_EVENT_ID).is_none());
    assert_eq!(
        connections[1]
            .headers
            .get(LAST_EVENT_ID)
            .and_then(|value| value.to_str().ok()),
        Some("2")
    );
}

#[tokio::test]
async fn a_stream_resumed_from_a_cursor_starts_after_it() {
    let (context_id, script) = scripted(None);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let stream = client
        .session_stream_with(&context_id, Some(SessionCursor(4)), fast())
        .unwrap();
    let events: Vec<ClientSessionEvent> = stream.map(Result::unwrap).collect().await;

    assert_eq!(seqs(&events), vec![5, 6]);
}

#[tokio::test]
async fn a_refused_credential_surfaces_once_and_is_not_retried() {
    let (context_id, script) = scripted(None);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (client, token) = sign_in(&instance).await;
    instance.refuse_credentials(true);

    let stream = client
        .session_stream_with(&context_id, None, fast())
        .unwrap();
    let items: Vec<_> = stream.collect().await;

    assert_eq!(items.len(), 1);
    let Some(Err(error)) = items.into_iter().next() else {
        panic!("expected one error");
    };
    assert!(matches!(error, PhoneError::Unauthorised));
    assert!(!format!("{error} {error:?} {client:?}").contains(&token));
    assert_eq!(requests_on(&instance, Route::Sessions).len(), 1);
}

#[tokio::test]
async fn a_finished_session_ends_at_the_servers_end_frame_without_a_terminal_event() {
    let held = summary(ExecutionMode::Remote, SessionState::Completed, 1);
    let context_id = held.context_id.clone();
    let script = SessionScript::new(held)
        .event(TurnIndex(0), AgUiEventBuilder::step_started("plan"))
        .event(TurnIndex(0), AgUiEventBuilder::step_finished("plan"));
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let stream = client
        .session_stream_with(&context_id, None, fast())
        .unwrap();
    let items: Vec<_> = stream.collect().await;

    assert_eq!(items.len(), 2, "{items:?}");
    assert!(items.iter().all(Result::is_ok), "{items:?}");
    assert_eq!(requests_on(&instance, Route::Sessions).len(), 1);
}

#[tokio::test]
async fn a_stream_that_never_finishes_gives_up_after_its_reconnect_budget() {
    let held = summary(ExecutionMode::Remote, SessionState::Running, 1);
    let context_id = held.context_id.clone();
    let script =
        SessionScript::new(held).event(TurnIndex(0), AgUiEventBuilder::step_started("plan"));
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let stream = client
        .session_stream_with(&context_id, None, fast())
        .unwrap();
    let items: Vec<_> = stream.collect().await;

    assert_eq!(items.len(), 2);
    assert!(items[0].is_ok());
    assert!(matches!(items[1], Err(PhoneError::Transport { .. })));
    assert_eq!(requests_on(&instance, Route::Sessions).len(), 4);
}

#[tokio::test]
async fn two_turns_stream_fully_in_order_with_each_turn_closed_by_its_event() {
    let (context_id, script) = two_turns(SessionState::Released, None);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let stream = client
        .session_stream_with(&context_id, None, fast())
        .unwrap();
    let events: Vec<ClientSessionEvent> = stream.map(Result::unwrap).collect().await;

    assert_eq!(seqs(&events), (0..14).collect::<Vec<_>>());
    let mut expected: Vec<u32> = vec![0; 7];
    expected.extend([1; 7]);
    assert_eq!(turns(&events), expected);
    assert_eq!(finished_at(&events), vec![6, 13]);
    assert_eq!(requests_on(&instance, Route::Sessions).len(), 1);
}

#[tokio::test]
async fn the_reader_reads_past_a_turn_and_ends_when_the_session_is_released() {
    let (context_id, script) = two_turns(SessionState::Running, None);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let mut stream = client
        .session_stream_with(&context_id, None, patient())
        .unwrap();
    let mut events = Vec::new();
    while events.len() < 14 {
        let Some(item) = stream.next().await else {
            panic!("the stream ended before the session did: {events:?}");
        };
        events.push(item.unwrap());
    }
    assert!(instance.set_session_state(&context_id, SessionState::Released));
    let rest: Vec<_> = stream.collect().await;

    assert_eq!(seqs(&events), (0..14).collect::<Vec<_>>());
    assert_eq!(finished_at(&events), vec![6, 13]);
    assert!(rest.is_empty(), "{rest:?}");
}

#[tokio::test]
async fn a_resume_across_the_turn_boundary_neither_drops_nor_repeats() {
    let (context_id, script) = two_turns(SessionState::Released, Some(7));
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let mut stream = client
        .session_stream_with(&context_id, None, fast())
        .unwrap();
    let mut events = Vec::new();
    while let Some(item) = stream.next().await {
        events.push(item.unwrap());
    }
    let resumed = client
        .session_stream_with(&context_id, Some(SessionCursor(6)), fast())
        .unwrap();
    let after_boundary: Vec<ClientSessionEvent> = resumed.map(Result::unwrap).collect().await;

    assert_eq!(seqs(&events), (0..14).collect::<Vec<_>>());
    assert_eq!(finished_at(&events), vec![6, 13]);
    assert_eq!(stream.cursor(), Some(SessionCursor(13)));
    let connections = requests_on(&instance, Route::Sessions);
    assert_eq!(connections.len(), 3);
    assert_eq!(
        connections[1]
            .headers
            .get(LAST_EVENT_ID)
            .and_then(|value| value.to_str().ok()),
        Some("6")
    );
    assert_eq!(seqs(&after_boundary), (7..14).collect::<Vec<_>>());
    assert_eq!(turns(&after_boundary), vec![1_u32; 7]);
}

#[tokio::test]
async fn a_turn_that_ends_in_run_error_is_followed_by_the_next_turn() {
    let held = summary(ExecutionMode::Remote, SessionState::Released, 1);
    let context_id = held.context_id.clone();
    let mut first = reply(&context_id);
    first.truncate(6);
    first.push(AgUiEventBuilder::run_error(
        "the role failed".to_owned(),
        None,
    ));
    let mut script = SessionScript::new(held);
    for event in first {
        script = script.event(TurnIndex(0), event);
    }
    for event in reply(&context_id) {
        script = script.event(TurnIndex(1), event);
    }
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let stream = client
        .session_stream_with(&context_id, None, fast())
        .unwrap();
    let items: Vec<_> = stream.collect().await;

    assert!(items.iter().all(Result::is_ok), "{items:?}");
    let events: Vec<ClientSessionEvent> = items.into_iter().map(Result::unwrap).collect();
    assert_eq!(seqs(&events), (0..14).collect::<Vec<_>>());
    assert!(matches!(
        events[6].event.as_agui(),
        AgUiEvent::RunError { .. }
    ));
    assert_eq!(events[6].turn, TurnIndex(0));
    assert_eq!(turns(&events[7..]), vec![1_u32; 7]);
    assert_eq!(finished_at(&events), vec![13]);
    assert_eq!(requests_on(&instance, Route::Sessions).len(), 1);
}
