//! The session stream: read to its terminal event, resumed after a drop
//! with no duplicate and no gap, and a refused credential surfaced once.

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
    let held = summary(ExecutionMode::Remote, SessionState::Running, 1);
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

fn seqs(events: &[ClientSessionEvent]) -> Vec<u64> {
    events.iter().map(|event| event.seq.0).collect()
}

#[tokio::test]
async fn a_stream_is_read_in_order_and_ends_at_its_terminal_event() {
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
