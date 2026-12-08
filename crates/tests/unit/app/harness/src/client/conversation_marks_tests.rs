//! A client folding a session's live events and one folding the snapshot
//! the instance marks from the same log hold the same message and tool call.

use chrono::{DateTime, TimeZone, Utc};
use serde_json::{Value, json};
use systemprompt_harness::client::chat::ConversationState;
use systemprompt_harness::client::core::{ObservedEvent, Phase};
use systemprompt_identifiers::engine::{MessageId as EngineMessageId, PartId, SessionId};
use systemprompt_identifiers::{AgentName, AiToolCallId, MessageId};
use systemprompt_models::agui::{
    AgUiEvent, CustomPayload, GenericCustomPayload, MessageRole, MessagesSnapshotPayload,
    TextMessageContentPayload, TextMessageEndPayload, TextMessageStartPayload,
    ToolCallResultPayload, ToolCallStartPayload,
};
use systemprompt_models::sessions::{
    ClientSessionEvent, SessionCursor, SessionCustomEvent, SnapshotMarks, StepFinishedPayload,
    StepUsage, SubtaskStartedPayload, ToolDeniedPayload, ToolOutputPayload, TurnIndex,
};

const CHILD: &str = "ses_00000000000030000000000009";

fn at(second: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 7, 9, 0, second).unwrap()
}

fn observed(seq: u64, event: AgUiEvent) -> ObservedEvent {
    let event = serde_json::from_value(serde_json::to_value(event).unwrap()).unwrap();
    ObservedEvent::from(ClientSessionEvent {
        seq: SessionCursor(seq),
        turn: TurnIndex(1),
        event,
    })
}

fn custom(timestamp: DateTime<Utc>, event: &SessionCustomEvent) -> AgUiEvent {
    let payload: GenericCustomPayload =
        serde_json::from_value(serde_json::to_value(event).unwrap()).unwrap();
    AgUiEvent::Custom {
        timestamp,
        payload: Box::new(CustomPayload::Generic(payload)),
    }
}

fn usage() -> StepUsage {
    StepUsage {
        input: 30,
        output: 9,
        cost_microdollars: Some(41),
        ..StepUsage::default()
    }
}

fn state() -> ConversationState {
    ConversationState::new(AgentName::new("assistant"), None, Phase::Empty)
}

fn live() -> ConversationState {
    let mut state = state();
    let events = vec![
        AgUiEvent::TextMessageStart {
            timestamp: at(1),
            payload: TextMessageStartPayload {
                message_id: MessageId::new("m-1"),
                role: MessageRole::Assistant,
            },
        },
        AgUiEvent::TextMessageContent {
            timestamp: at(1),
            payload: TextMessageContentPayload {
                message_id: MessageId::new("m-1"),
                delta: "Looking".to_owned(),
            },
        },
        AgUiEvent::TextMessageEnd {
            timestamp: at(2),
            payload: TextMessageEndPayload {
                message_id: MessageId::new("m-1"),
            },
        },
        custom(
            at(2),
            &SessionCustomEvent::StepFinished(StepFinishedPayload {
                part_id: PartId::parse("prt_00000000000030000000000005").unwrap(),
                message_id: EngineMessageId::parse("msg_00000000000030000000000003").unwrap(),
                text_message_ids: vec![MessageId::new("m-1")],
                reason: "tool_calls".to_owned(),
                usage: usage(),
                model: Some("model-a".to_owned()),
            }),
        ),
        AgUiEvent::ToolCallStart {
            timestamp: at(3),
            payload: ToolCallStartPayload {
                tool_call_id: AiToolCallId::new("call-1"),
                tool_call_name: "task".to_owned(),
                parent_message_id: None,
            },
        },
        custom(
            at(3),
            &SessionCustomEvent::SubtaskStarted(SubtaskStartedPayload {
                part_id: PartId::parse("prt_00000000000030000000000006").unwrap(),
                child_session: SessionId::parse(CHILD).unwrap(),
                tool_call_id: Some(AiToolCallId::new("call-1")),
                agent: Some("explore".to_owned()),
                description: None,
                child_context: None,
            }),
        ),
        AgUiEvent::ToolCallResult {
            timestamp: at(4),
            payload: ToolCallResultPayload {
                message_id: MessageId::new("r-1"),
                tool_call_id: AiToolCallId::new("call-1"),
                content: json!("refused"),
                role: MessageRole::Tool,
            },
        },
        custom(
            at(4),
            &SessionCustomEvent::ToolOutput(ToolOutputPayload {
                tool_call_id: AiToolCallId::new("call-1"),
                tool: "task".to_owned(),
                output: "refused".to_owned(),
                failed: true,
            }),
        ),
        custom(
            at(4),
            &SessionCustomEvent::ToolDenied(ToolDeniedPayload {
                tool_call_id: AiToolCallId::new("call-1"),
                by: "policy".to_owned(),
                reason: None,
            }),
        ),
    ];
    for (seq, event) in events.into_iter().enumerate() {
        state.absorb(&observed(seq as u64 + 1, event));
    }
    state
}

fn marked(mut object: Value, marks: &SnapshotMarks) -> Value {
    if let (Some(fields), Value::Object(added)) =
        (object.as_object_mut(), serde_json::to_value(marks).unwrap())
    {
        fields.extend(added);
    }
    object
}

fn snapshotted() -> ConversationState {
    let text = marked(
        json!({"id": "m-1", "role": "assistant", "content": "Looking"}),
        &SnapshotMarks {
            created_at: Some(at(1)),
            completed_at: Some(at(2)),
            usage: Some(usage()),
            model: Some("model-a".to_owned()),
            finish: Some("tool_calls".to_owned()),
            ..SnapshotMarks::default()
        },
    );
    let call = marked(
        json!({"id": "call-1", "type": "function", "function": {"name": "task", "arguments": ""}}),
        &SnapshotMarks {
            created_at: Some(at(3)),
            completed_at: Some(at(4)),
            failed: Some(true),
            denied: Some(true),
            child_session: Some(SessionId::parse(CHILD).unwrap()),
            child_agent: Some("explore".to_owned()),
            ..SnapshotMarks::default()
        },
    );
    let calls = json!({"id": "a-1", "role": "assistant", "toolCalls": [call]});
    let result = json!({"id": "r-1", "role": "tool", "toolCallId": "call-1", "content": "refused"});
    let mut state = state();
    state.absorb(&observed(
        1,
        AgUiEvent::MessagesSnapshot {
            timestamp: at(5),
            payload: MessagesSnapshotPayload {
                messages: vec![text, calls, result],
            },
        },
    ));
    state
}

#[test]
fn the_snapshot_marks_and_the_live_events_fold_to_the_same_message() {
    let (live, snapshot) = (live(), snapshotted());
    let from_live = live
        .messages
        .iter()
        .find(|m| m.message_id.as_str() == "m-1")
        .unwrap();
    let from_snapshot = snapshot
        .messages
        .iter()
        .find(|m| m.message_id.as_str() == "m-1")
        .unwrap();
    assert_eq!(from_live.created_at, from_snapshot.created_at);
    assert_eq!(from_live.completed_at, from_snapshot.completed_at);
    assert_eq!(from_live.usage, from_snapshot.usage);
    assert_eq!(from_live.model, from_snapshot.model);
    assert_eq!(from_live.finish, from_snapshot.finish);
    assert_eq!(from_live.finish.as_deref(), Some("tool_calls"));
}

#[test]
fn the_snapshot_marks_and_the_live_events_fold_to_the_same_tool_call() {
    let (live, snapshot) = (live(), snapshotted());
    let from_live = &live.tools[0];
    let from_snapshot = &snapshot.tools[0];
    assert_eq!(from_live.created_at, from_snapshot.created_at);
    assert_eq!(from_live.completed_at, from_snapshot.completed_at);
    assert_eq!(from_live.failed, from_snapshot.failed);
    assert_eq!(from_live.denied, Some(true));
    assert_eq!(from_live.denied, from_snapshot.denied);
    assert_eq!(from_live.child_session, from_snapshot.child_session);
    assert_eq!(live.subtasks.len(), 1);
    assert_eq!(snapshot.subtasks.len(), 1);
    assert_eq!(
        live.subtasks[0].child_session,
        snapshot.subtasks[0].child_session
    );
    assert_eq!(live.subtasks[0].agent, snapshot.subtasks[0].agent);
}
