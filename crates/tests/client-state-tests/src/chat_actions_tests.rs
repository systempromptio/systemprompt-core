//! A conversation's actions beyond composing: stopping its session,
//! retrying a failed stream from its cursor, following the next turn after
//! a steer on a live stream, the calls it holds for
//! approval, its one ordered transcript, a messages snapshot, dictation
//! spacing, upload progress over several parts, and the paged history.

use chrono::Utc;
use serde_json::json;
use systemprompt_harness::client::chat::{
    AttachmentState, Conversation, ConversationAction, ConversationState, History, HistoryAction,
    TranscriptEntry,
};
use systemprompt_harness::client::core::{Phase, StreamEnd, StreamPhase};
use systemprompt_identifiers::{AiToolCallId, CallId, ContextId, MessageId, TaskId};
use systemprompt_models::agui::{
    AgUiEvent, AgUiEventBuilder, CustomPayload, GenericCustomPayload, MessageRole,
    MessagesSnapshotPayload,
};
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::sessions::{
    ApprovalDecidedPayload, ApprovalOutcome, ApprovalRequestedPayload, ClientControl,
    ExecutionMode, SessionState, TurnIndex,
};
use systemprompt_scripted_instance::{Route, ScriptedInstance, SessionScript};

use crate::chat_tests::file;
use crate::fixture::{Phone, Recorder, agent, approval, requests_on, signed_in, summary, until};

fn custom(name: &str, value: serde_json::Value) -> AgUiEvent {
    AgUiEvent::Custom {
        timestamp: Utc::now(),
        payload: Box::new(CustomPayload::Generic(GenericCustomPayload {
            name: name.to_owned(),
            value,
        })),
    }
}

fn scripted(state: SessionState, events: Vec<AgUiEvent>) -> (ContextId, SessionScript) {
    let held = summary(ExecutionMode::Remote, state, 1);
    let context_id = held.context_id.clone();
    let script = events
        .into_iter()
        .fold(SessionScript::new(held), |script, event| {
            script.event(TurnIndex(0), event)
        });
    (context_id, script)
}

/// A conversation opened on a scripted session, once its stream ended,
/// with the signed-in phone it was opened from.
async fn opened(
    instance: &ScriptedInstance,
    context_id: ContextId,
) -> (Phone, Conversation, ConversationState) {
    let phone = signed_in(instance).await;
    let conversation = Conversation::open(&phone.context, context_id)
        .await
        .unwrap()
        .unwrap();
    let done = until(conversation.cell(), |state| {
        matches!(state.stream, StreamPhase::Ended(_))
    })
    .await;
    (phone, conversation, done)
}

#[tokio::test]
async fn stop_cancels_the_started_session_once() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let conversation = Conversation::start(&phone.context, agent()).unwrap();

    conversation.act(ConversationAction::Stop).await;
    let unstarted = instance.controls().len();
    conversation
        .act(ConversationAction::Edit("Tidy the docs".to_owned()))
        .await;
    conversation.act(ConversationAction::Send).await;
    conversation.act(ConversationAction::Stop).await;
    conversation.act(ConversationAction::Stop).await;
    let stopped = conversation.state();

    assert_eq!(unstarted, 0, "nothing is stopped before the session exists");
    let controls = instance.controls();
    assert_eq!(controls.len(), 1, "one cancel, sent once");
    assert_eq!(controls[0].command, ClientControl::Cancel);
    assert_eq!(Some(controls[0].context_id.clone()), stopped.context_id);
    assert!(stopped.stopped);
    assert!(!stopped.stopping);
    assert_eq!(stopped.control_fault, None);
}

#[tokio::test]
async fn retry_resumes_a_failed_stream_from_its_cursor() {
    let message = MessageId::generate();
    let (context_id, script) = scripted(
        SessionState::Running,
        vec![
            AgUiEventBuilder::text_message_start(message.clone(), MessageRole::Assistant),
            AgUiEventBuilder::text_message_content(message.clone(), "Tidying "),
        ],
    );
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (_phone, conversation, failed) = opened(&instance, context_id.clone()).await;
    assert!(matches!(
        failed.stream,
        StreamPhase::Ended(StreamEnd::Failed(_))
    ));

    let before = requests_on(&instance, Route::Sessions).len();
    for event in [
        AgUiEventBuilder::text_message_content(message.clone(), "the docs"),
        AgUiEventBuilder::text_message_end(message),
        AgUiEventBuilder::run_finished(context_id.clone(), TaskId::generate(), None),
    ] {
        assert!(instance.append_event(&context_id, TurnIndex(0), event));
    }
    assert!(instance.set_session_state(&context_id, SessionState::Released));
    conversation.act(ConversationAction::Retry).await;
    let done = until(conversation.cell(), |state| {
        state.stream == StreamPhase::Ended(StreamEnd::Finished)
    })
    .await;

    let seqs: Vec<u64> = done.events.iter().map(|event| event.seq.0).collect();
    assert_eq!(seqs, vec![0, 1, 2, 3, 4], "no duplicate, no gap");
    assert_eq!(done.messages[0].text, "Tidying the docs");
    let resumed = requests_on(&instance, Route::Sessions)
        .into_iter()
        .skip(before)
        .find_map(|record| {
            record
                .headers
                .get("last-event-id")
                .map(|value| value.to_str().unwrap().to_owned())
        });
    assert_eq!(
        resumed.as_deref(),
        Some("1"),
        "resumed after the last event held"
    );
}

#[tokio::test]
async fn the_held_calls_of_the_session_are_named_until_decided() {
    let waiting = approval(15);
    let decided = approval(15);
    let requested = |view| json!(ApprovalRequestedPayload { approval: view });
    let (context_id, script) = scripted(
        SessionState::AwaitingApproval,
        vec![
            custom("approval_requested", requested(waiting.clone())),
            custom("approval_requested", requested(decided.clone())),
            custom(
                "approval_decided",
                json!(ApprovalDecidedPayload {
                    call_id: decided.call_id.clone(),
                    outcome: ApprovalOutcome::Allowed,
                    decided_by: None,
                    decided_by_name: None,
                    decided_at: Utc::now(),
                }),
            ),
            custom("skill_note", json!({"call_id": CallId::generate()})),
        ],
    );
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (_phone, _conversation, done) = opened(&instance, context_id).await;

    assert_eq!(done.held.len(), 1);
    assert_eq!(done.held[0].call_id, waiting.call_id);
    assert_eq!(done.held[0].tool, waiting.tool);
    assert_eq!(done.held[0].summary, waiting.summary);
    assert_eq!(done.held[0].expires_at, waiting.expires_at);
}

#[tokio::test]
async fn the_transcript_orders_replies_tools_and_sent_messages() {
    let message = MessageId::generate();
    let call = AiToolCallId::generate();
    let (context_id, script) = scripted(
        SessionState::Idle,
        vec![
            AgUiEventBuilder::text_message_start(message.clone(), MessageRole::Assistant),
            AgUiEventBuilder::text_message_end(message),
            AgUiEventBuilder::tool_call_start(call.clone(), "edit".to_owned(), None),
            AgUiEventBuilder::tool_call_end(call),
        ],
    );
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (_phone, conversation, _done) = opened(&instance, context_id).await;

    conversation
        .act(ConversationAction::Edit("And the README".to_owned()))
        .await;
    conversation.act(ConversationAction::Send).await;
    let state = conversation.state();

    assert_eq!(
        state.transcript,
        vec![
            TranscriptEntry::Message { index: 0 },
            TranscriptEntry::Tool { index: 0 },
            TranscriptEntry::Sent { index: 0 },
        ]
    );
    assert_eq!(state.sent[0].text, "And the README");
}

#[tokio::test]
async fn a_messages_snapshot_replaces_the_messages_and_tools() {
    let live = MessageId::generate();
    let snapshot = AgUiEvent::MessagesSnapshot {
        timestamp: Utc::now(),
        payload: MessagesSnapshotPayload {
            messages: vec![
                json!({"id": "m0", "role": "user", "content": "Tidy the docs"}),
                json!({"id": "m1", "role": "assistant", "toolCalls": [
                    {"id": "call-1", "type": "function", "function": {"name": "edit", "arguments": "{}"}}
                ]}),
                json!({"id": "m2", "role": "tool", "toolCallId": "call-1", "content": "ok"}),
                json!({"id": "m3", "role": "assistant", "content": "Done"}),
            ],
        },
    };
    let (context_id, script) = scripted(
        SessionState::Idle,
        vec![
            AgUiEventBuilder::text_message_start(MessageId::generate(), MessageRole::Assistant),
            snapshot,
            AgUiEventBuilder::text_message_start(live, MessageRole::Assistant),
        ],
    );
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let (_phone, _conversation, done) = opened(&instance, context_id).await;

    let texts: Vec<(&str, MessageRole, bool)> = done
        .messages
        .iter()
        .map(|message| (message.text.as_str(), message.role, message.complete))
        .collect();
    assert_eq!(
        texts,
        vec![
            ("Tidy the docs", MessageRole::User, true),
            ("Done", MessageRole::Assistant, true),
            ("", MessageRole::Assistant, false),
        ]
    );
    assert_eq!(done.tools.len(), 1);
    assert_eq!(done.tools[0].name, "edit");
    assert!(done.tools[0].finished && done.tools[0].has_result);
    assert_eq!(
        done.transcript,
        vec![
            TranscriptEntry::Message { index: 0 },
            TranscriptEntry::Tool { index: 0 },
            TranscriptEntry::Message { index: 1 },
            TranscriptEntry::Message { index: 2 },
        ]
    );
}

#[tokio::test]
async fn dictated_text_joins_the_composer_with_one_space() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let conversation = Conversation::start(&phone.context, agent()).unwrap();

    conversation
        .act(ConversationAction::Edit("Tidy".to_owned()))
        .await;
    conversation
        .act(ConversationAction::Dictated("the docs".to_owned()))
        .await;
    conversation
        .act(ConversationAction::Dictated(", please".to_owned()))
        .await;
    conversation
        .act(ConversationAction::Dictated(" now".to_owned()))
        .await;

    let composer = conversation.state().composer;
    assert_eq!(composer.text, "Tidy the docs, please now");
    assert!(composer.dictated);
}

#[tokio::test]
async fn a_large_attachment_reports_its_progress_part_by_part() {
    let size = 9 * 1024 * 1024;
    let instance = ScriptedInstance::builder()
        .attachment_limits(AttachmentLimits {
            max_bytes: 10 * 1024 * 1024,
            allowed_types: vec!["application/pdf".to_owned()],
        })
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let conversation = Conversation::start(&phone.context, agent()).unwrap();
    let recorder = Recorder::of(conversation.cell());

    conversation
        .act(ConversationAction::Attach(file(
            "plan.pdf",
            "application/pdf",
            size,
        )))
        .await;

    let sent = |state: &ConversationState| {
        state
            .composer
            .attachments
            .first()
            .and_then(|attachment| match &attachment.state {
                AttachmentState::Uploading { sent_bytes, .. } => Some(*sent_bytes),
                _ => None,
            })
    };
    recorder.assert_passes(&[
        ("opening", &|s: &ConversationState| {
            s.composer
                .attachments
                .first()
                .is_some_and(|a| a.state == AttachmentState::Opening)
        }),
        ("opened", &|s| sent(s) == Some(0)),
        ("first part", &|s| sent(s) == Some(8 * 1024 * 1024)),
        ("uploaded", &|s| {
            s.composer
                .attachments
                .first()
                .is_some_and(|a| matches!(a.state, AttachmentState::Uploaded { .. }))
        }),
    ]);
    assert_eq!(instance.uploads()[0].received_parts, vec![1, 2]);
}

#[tokio::test]
async fn the_history_lists_past_conversations_page_by_page() {
    let mut builder = ScriptedInstance::builder();
    for age in 0..27 {
        builder = builder.session(SessionScript::new(summary(
            ExecutionMode::Remote,
            SessionState::Completed,
            age,
        )));
    }
    let instance = builder.start().await.unwrap();
    let phone = signed_in(&instance).await;
    let history = History::new(&phone.context).unwrap();

    history.act(HistoryAction::NextPage).await;
    let unloaded = history.state();
    history.act(HistoryAction::Refresh).await;
    let first = history.state();
    history.act(HistoryAction::NextPage).await;
    let all = history.state();

    assert_eq!(unloaded.phase, Phase::Loading, "no page before the first");
    assert_eq!(first.conversations.len(), 25);
    assert!(first.next_cursor.is_some());
    assert_eq!(first.phase, Phase::Content);
    assert_eq!(all.conversations.len(), 27);
    assert_eq!(all.next_cursor, None);
    assert!(
        all.conversations
            .windows(2)
            .all(|pair| pair[0].created_at >= pair[1].created_at),
        "newest first"
    );
}

#[tokio::test]
async fn a_steer_on_a_live_stream_follows_the_next_turn() {
    let first = MessageId::generate();
    let (context_id, script) = scripted(
        SessionState::Running,
        vec![
            AgUiEventBuilder::text_message_start(first.clone(), MessageRole::Assistant),
            AgUiEventBuilder::text_message_content(first.clone(), "First"),
            AgUiEventBuilder::text_message_end(first),
            AgUiEventBuilder::run_finished(ContextId::generate(), TaskId::generate(), None),
        ],
    );
    let instance = ScriptedInstance::builder()
        .session(script.hold_open())
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let conversation = Conversation::open(&phone.context, context_id.clone())
        .await
        .unwrap()
        .unwrap();
    until(conversation.cell(), |state| {
        state.stream == StreamPhase::Live && state.events.len() == 4
    })
    .await;

    let second = MessageId::generate();
    for event in [
        AgUiEventBuilder::text_message_start(second.clone(), MessageRole::Assistant),
        AgUiEventBuilder::text_message_content(second.clone(), "Second"),
        AgUiEventBuilder::text_message_end(second),
    ] {
        assert!(instance.append_event(&context_id, TurnIndex(1), event));
    }
    assert!(instance.set_session_state(&context_id, SessionState::Released));
    conversation
        .act(ConversationAction::Edit("And the next".to_owned()))
        .await;
    conversation.act(ConversationAction::Send).await;
    let followed = until(conversation.cell(), |state| state.events.len() == 7).await;

    let seqs: Vec<u64> = followed.events.iter().map(|event| event.seq.0).collect();
    assert_eq!(seqs, (0..7).collect::<Vec<_>>(), "no duplicate, no gap");
    let texts: Vec<&str> = followed
        .messages
        .iter()
        .map(|message| message.text.as_str())
        .collect();
    assert_eq!(texts, ["First", "Second"]);
}
