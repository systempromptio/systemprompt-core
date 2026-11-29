//! Scenarios 6, 7 and 25 to 27: agents and a streamed reply, a reply
//! resumed across a dropped stream, attachments uploaded within and refused
//! over the instance's limits, and dictated text.

use systemprompt_client::LimitRefusal;
use systemprompt_harness::client::chat::{
    Agents, AgentsAction, AttachmentFile, AttachmentState, Conversation, ConversationAction,
    ConversationState, SendFault,
};
use systemprompt_harness::client::core::{Phase, StreamEnd, StreamPhase};
use systemprompt_identifiers::{ContextId, MessageId, TaskId};
use systemprompt_models::a2a::AgentCard;
use systemprompt_models::agui::{AgUiEventBuilder, MessageRole};
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::sessions::{ExecutionMode, SessionState, TurnIndex};
use systemprompt_scripted_instance::{Route, ScriptedInstance, SessionScript};

use crate::fixture::{Recorder, agent, requests_on, signed_in, summary, until};

fn reply(context_id: &ContextId) -> Vec<systemprompt_models::agui::AgUiEvent> {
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

fn chat(drop_after: Option<usize>) -> (ContextId, SessionScript) {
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

fn card() -> AgentCard {
    AgentCard::builder(
        "scripted-agent".to_owned(),
        "An agent".to_owned(),
        "http://127.0.0.1/agent".to_owned(),
        "1.0.0".to_owned(),
    )
    .build()
}

fn limits() -> AttachmentLimits {
    AttachmentLimits {
        max_bytes: 10 * 1024 * 1024,
        allowed_types: vec!["image/*".to_owned(), "application/pdf".to_owned()],
    }
}

pub(crate) fn file(name: &str, mime: &str, size: usize) -> AttachmentFile {
    AttachmentFile {
        name: name.to_owned(),
        mime: mime.to_owned(),
        content: (0..size)
            .map(|at| u8::try_from(at % 251).unwrap())
            .collect(),
    }
}

#[tokio::test]
async fn scenario_06_agents_are_listed_and_a_chat_streams_its_reply() {
    let (context_id, script) = chat(None);
    let instance = ScriptedInstance::builder()
        .agent(card())
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let agents = Agents::new(&phone.context).unwrap();

    agents.act(AgentsAction::Refresh).await;
    let conversation = Conversation::open(&phone.context, context_id)
        .await
        .unwrap()
        .unwrap();
    let recorder = Recorder::of(conversation.cell());
    let done = until(conversation.cell(), |state| {
        matches!(state.stream, StreamPhase::Ended(_))
    })
    .await;

    assert_eq!(agents.state().agents.len(), 1);
    assert_eq!(agents.state().phase, Phase::Content);
    assert_eq!(done.stream, StreamPhase::Ended(StreamEnd::Finished));
    assert_eq!(done.messages.len(), 1);
    assert_eq!(done.messages[0].text, "Tidying the docs");
    assert!(done.messages[0].complete);
    recorder.assert_passes(&[
        ("partial reply", &|s: &ConversationState| {
            s.messages.first().is_some_and(|m| !m.complete)
        }),
        ("complete reply", &|s| {
            s.messages.first().is_some_and(|m| m.complete)
        }),
    ]);
}

#[tokio::test]
async fn scenario_07_a_dropped_stream_resumes_from_its_cursor() {
    let (context_id, script) = chat(Some(3));
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;

    let conversation = Conversation::open(&phone.context, context_id)
        .await
        .unwrap()
        .unwrap();
    let done = until(conversation.cell(), |state| {
        matches!(state.stream, StreamPhase::Ended(_))
    })
    .await;

    let seqs: Vec<u64> = done.events.iter().map(|event| event.seq.0).collect();
    assert_eq!(seqs, (0..7).collect::<Vec<_>>(), "no duplicate, no gap");
    assert_eq!(done.messages[0].text, "Tidying the docs");
    let resumed: Vec<_> = requests_on(&instance, Route::Sessions)
        .into_iter()
        .filter_map(|record| {
            record
                .headers
                .get("last-event-id")
                .map(|value| value.to_str().unwrap().to_owned())
        })
        .collect();
    assert_eq!(resumed, vec!["2".to_owned()]);
}

#[tokio::test]
async fn scenario_25_a_photo_and_a_file_are_uploaded_and_placed_in_the_workspace() {
    let instance = ScriptedInstance::builder()
        .attachment_limits(limits())
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let conversation = Conversation::start(&phone.context, agent()).unwrap();

    conversation
        .act(ConversationAction::Attach(file(
            "photo.jpg",
            "image/jpeg",
            2048,
        )))
        .await;
    conversation
        .act(ConversationAction::Attach(file(
            "plan.pdf",
            "application/pdf",
            4096,
        )))
        .await;
    conversation
        .act(ConversationAction::Edit("Summarise these".to_owned()))
        .await;
    let composed = conversation.state().composer;
    conversation.act(ConversationAction::Send).await;
    let sent = conversation.state();

    assert!(
        composed
            .attachments
            .iter()
            .all(|attachment| matches!(attachment.state, AttachmentState::Uploaded { .. }))
    );
    assert_eq!(composed.attachments[0].spec.size, 2048);
    assert_eq!(
        requests_on(&instance, Route::Upload).len(),
        6,
        "each file is opened, sent in one part and completed"
    );
    assert!(
        instance
            .uploads()
            .iter()
            .all(|upload| upload.status == "completed" && upload.missing_parts.is_empty())
    );
    let start = requests_on(&instance, Route::Sessions)
        .into_iter()
        .find(|record| record.method == "POST")
        .expect("the session was started");
    let body = start.body.json().unwrap();
    assert_eq!(body["prompt"], "Summarise these");
    assert_eq!(body["workspace"]["kind"], "uploaded_bundle");
    let ids: Vec<String> = composed
        .upload_ids()
        .iter()
        .map(|id| id.as_str().to_owned())
        .collect();
    assert_eq!(body["workspace"]["upload_ids"], serde_json::json!(ids));
    assert!(sent.context_id.is_some());
    assert_eq!(sent.sent.len(), 1);
    assert_eq!(sent.sent[0].attachments.len(), 2);
    assert!(sent.composer.attachments.is_empty());
}

#[tokio::test]
async fn scenario_26_an_attachment_over_the_limit_is_refused_before_upload() {
    let instance = ScriptedInstance::builder()
        .attachment_limits(limits())
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let conversation = Conversation::start(&phone.context, agent()).unwrap();

    conversation
        .act(ConversationAction::Attach(file(
            "video.jpg",
            "image/jpeg",
            20 * 1024 * 1024,
        )))
        .await;
    conversation.act(ConversationAction::Send).await;
    let state = conversation.state();
    conversation
        .act(ConversationAction::Detach { index: 0 })
        .await;
    conversation.act(ConversationAction::Send).await;
    let detached = conversation.state();

    let AttachmentState::Refused(LimitRefusal::Attachment {
        size,
        limits: limit,
        ..
    }) = &state.composer.attachments[0].state
    else {
        panic!("expected a refusal: {state:?}");
    };
    assert_eq!(*size, 20 * 1024 * 1024);
    assert_eq!(limit, &limits(), "the limit is reported");
    assert!(
        requests_on(&instance, Route::Upload).is_empty(),
        "nothing was uploaded"
    );
    assert_eq!(
        state.send_fault,
        Some(SendFault::AttachmentsRefused),
        "a refused attachment blocks the send until it is removed"
    );
    assert!(state.context_id.is_none());
    assert_eq!(detached.send_fault, Some(SendFault::Empty));
}

#[tokio::test]
async fn scenario_27_dictated_text_is_sent_only_when_the_user_sends() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let conversation = Conversation::start(&phone.context, agent()).unwrap();
    let before = instance.requests().len();

    conversation
        .act(ConversationAction::Dictated("Tidy the docs".to_owned()))
        .await;
    let dictated = conversation.state();
    let after_dictation = instance.requests().len();
    conversation.act(ConversationAction::Send).await;

    assert_eq!(dictated.composer.text, "Tidy the docs");
    assert!(dictated.composer.dictated);
    assert_eq!(after_dictation, before, "dictation sends nothing");
    let started = requests_on(&instance, Route::Sessions)
        .into_iter()
        .find(|record| record.method == "POST")
        .unwrap();
    assert_eq!(started.body.json().unwrap()["prompt"], "Tidy the docs");
    assert!(
        instance
            .requests()
            .iter()
            .all(|record| record.route != Route::Upload && record.route != Route::Unrouted)
    );
}
