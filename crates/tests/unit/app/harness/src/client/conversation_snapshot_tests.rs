//! A messages snapshot that lands in the middle of a reply keeps the open
//! message and tool call, and the deltas after it keep extending them.

use chrono::Utc;
use systemprompt_harness::client::chat::{ConversationState, MAX_KEPT_EVENTS};
use systemprompt_harness::client::core::{ObservedEvent, Phase};
use systemprompt_identifiers::{AgentName, AiToolCallId, MessageId};
use systemprompt_models::agui::{
    AgUiEvent, MessageRole, MessagesSnapshotPayload, TextMessageContentPayload,
    TextMessageStartPayload, ToolCallStartPayload,
};
use systemprompt_models::sessions::{ClientSessionEvent, SessionCursor, TurnIndex};

fn observed(seq: u64, event: AgUiEvent) -> ObservedEvent {
    let event = serde_json::from_value(serde_json::to_value(event).expect("event serializes"))
        .expect("a client event");
    ObservedEvent::from(ClientSessionEvent {
        seq: SessionCursor(seq),
        turn: TurnIndex(1),
        event,
    })
}

fn start(id: &str) -> AgUiEvent {
    AgUiEvent::TextMessageStart {
        timestamp: Utc::now(),
        payload: TextMessageStartPayload {
            message_id: MessageId::new(id),
            role: MessageRole::Assistant,
        },
    }
}

fn delta(id: &str, text: &str) -> AgUiEvent {
    AgUiEvent::TextMessageContent {
        timestamp: Utc::now(),
        payload: TextMessageContentPayload {
            message_id: MessageId::new(id),
            delta: text.to_owned(),
        },
    }
}

fn snapshot(messages: Vec<serde_json::Value>) -> AgUiEvent {
    AgUiEvent::MessagesSnapshot {
        timestamp: Utc::now(),
        payload: MessagesSnapshotPayload { messages },
    }
}

fn state() -> ConversationState {
    ConversationState::new(AgentName::new("assistant"), None, Phase::Empty)
}

#[test]
fn a_snapshot_mid_reply_keeps_the_open_message_and_its_later_deltas() {
    let mut state = state();
    state.absorb(&observed(1, start("m-1")));
    state.absorb(&observed(2, delta("m-1", "Hello ")));
    state.absorb(&observed(
        3,
        snapshot(vec![serde_json::json!({
            "id": "u-1", "role": "user", "content": "hi"
        })]),
    ));
    state.absorb(&observed(4, delta("m-1", "world")));

    let reply = state
        .messages
        .iter()
        .find(|message| message.message_id == MessageId::new("m-1"))
        .expect("the open reply survives the snapshot");
    assert_eq!(reply.text, "Hello world");
    assert!(!reply.complete);
    assert_eq!(state.messages.len(), 2);
    assert_eq!(state.transcript.len(), 2);
}

#[test]
fn a_snapshot_holding_less_of_an_open_message_keeps_the_streamed_text() {
    let mut state = state();
    state.absorb(&observed(1, start("m-1")));
    state.absorb(&observed(2, delta("m-1", "Hello there")));
    state.absorb(&observed(
        3,
        snapshot(vec![serde_json::json!({
            "id": "m-1", "role": "assistant", "content": "Hello"
        })]),
    ));

    assert_eq!(state.messages.len(), 1);
    assert_eq!(state.messages[0].text, "Hello there");
    assert!(!state.messages[0].complete);
}

#[test]
fn an_open_tool_call_survives_a_snapshot() {
    let mut state = state();
    state.absorb(&observed(
        1,
        AgUiEvent::ToolCallStart {
            timestamp: Utc::now(),
            payload: ToolCallStartPayload {
                tool_call_id: AiToolCallId::new("t-1"),
                tool_call_name: "fetch_page".to_owned(),
                parent_message_id: None,
            },
        },
    ));
    state.absorb(&observed(2, snapshot(Vec::new())));

    assert_eq!(state.tools.len(), 1);
    assert!(!state.tools[0].finished);
}

#[test]
fn a_delta_for_an_unseen_message_opens_it_instead_of_being_dropped() {
    let mut state = state();
    state.absorb(&observed(1, delta("m-9", "late")));

    assert_eq!(state.messages.len(), 1);
    assert_eq!(state.messages[0].text, "late");
    assert!(!state.messages[0].complete);
}

#[test]
fn a_long_reply_keeps_only_the_last_events_and_the_whole_text() {
    let mut state = state();
    state.absorb(&observed(1, start("m-1")));
    let tokens = MAX_KEPT_EVENTS * 2;
    let mut seq = 1;
    for _ in 0..tokens {
        seq += 1;
        state.absorb(&observed(seq, delta("m-1", "a")));
    }

    assert_eq!(state.events.len(), MAX_KEPT_EVENTS);
    assert_eq!(state.messages[0].text.len(), tokens);
    assert_eq!(
        state.events.last().map(|event| event.seq),
        Some(SessionCursor(seq))
    );
}
