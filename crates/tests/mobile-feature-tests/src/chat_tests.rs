//! Chat: the agent directory, a conversation that streams its reply
//! assembled into one message, attachments uploaded and sent, stopping a
//! conversation, the history and its chat filter, and a refused open
//! carrying its fault.

use systemprompt_identifiers::{AgentName, ContextId, MessageId, TaskId};
use systemprompt_mobile::{
    AttachmentProgress, ConversationStatus, FeatureFault, FeaturePhase, MobileError, StreamPhase,
    TranscriptItem,
};
use systemprompt_models::a2a::AgentCard;
use systemprompt_models::agui::{AgUiEvent, AgUiEventBuilder, MessageRole};
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::sessions::{ClientControl, SessionState, TurnIndex};
use systemprompt_scripted_instance::{ScriptedInstance, SessionScript};

use crate::fixture::{AGENT, signed_in, summary, until};

fn reply(context_id: &ContextId) -> Vec<AgUiEvent> {
    let message = MessageId::generate();
    vec![
        AgUiEventBuilder::text_message_start(message.clone(), MessageRole::Assistant),
        AgUiEventBuilder::text_message_content(message.clone(), "Tidying "),
        AgUiEventBuilder::text_message_content(message.clone(), "the docs"),
        AgUiEventBuilder::text_message_end(message),
        AgUiEventBuilder::run_finished(context_id.clone(), TaskId::generate(), None),
    ]
}

fn card() -> AgentCard {
    AgentCard::builder(
        AGENT.to_owned(),
        "An agent".to_owned(),
        "http://127.0.0.1/agent".to_owned(),
        "1.0.0".to_owned(),
    )
    .build()
}

#[tokio::test]
async fn the_agents_are_listed_and_a_conversation_streams_its_reply() {
    let held = summary(SessionState::Released, 1);
    let context_id = held.context_id.clone();
    let mut script = SessionScript::new(held);
    for event in reply(&context_id) {
        script = script.event(TurnIndex(0), event);
    }
    let instance = ScriptedInstance::builder()
        .agent(card())
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let chat = phone.app.chat().unwrap();
    let agents = chat.agents().unwrap();

    agents.refresh().await.unwrap();
    let conversation = chat.open(context_id.clone()).await.unwrap();
    let done = until(
        || conversation.state(),
        |state| state.stream == StreamPhase::Finished,
    )
    .await;

    let listed = agents.state();
    assert_eq!(listed.phase, FeaturePhase::Content);
    assert_eq!(listed.agents.len(), 1);
    assert_eq!(listed.agents[0].name, AGENT);
    assert_eq!(done.context_id, Some(context_id));
    assert_eq!(done.messages.len(), 1);
    assert_eq!(done.messages[0].text, "Tidying the docs");
    assert!(done.messages[0].complete);
    assert_eq!(done.events.len(), 5);
}

#[tokio::test]
async fn an_empty_composer_sends_nothing_and_dictated_text_is_held() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let conversation = phone
        .app
        .chat()
        .unwrap()
        .start(crate::fixture::agent())
        .unwrap();

    conversation.send().await.unwrap();
    let refused = conversation.state();
    conversation
        .dictated("tidy the docs".to_owned())
        .await
        .unwrap();

    assert_eq!(
        refused.send_fault,
        Some(systemprompt_mobile::ChatSendFault::Empty)
    );
    assert_eq!(refused.context_id, None);
    let composed = conversation.state().composer;
    assert_eq!(composed.text, "tidy the docs");
    assert!(composed.dictated);
}

#[tokio::test]
async fn an_attachment_is_uploaded_before_it_is_sent_and_the_session_stops() {
    let instance = ScriptedInstance::builder()
        .attachment_limits(AttachmentLimits {
            max_bytes: 1024 * 1024,
            allowed_types: vec!["image/*".to_owned()],
        })
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let conversation = phone
        .app
        .chat()
        .unwrap()
        .start(crate::fixture::agent())
        .unwrap();

    conversation
        .attach(
            "photo.jpg".to_owned(),
            "image/jpeg".to_owned(),
            vec![7; 2048],
        )
        .await
        .unwrap();
    conversation
        .attach("clip.mp4".to_owned(), "video/mp4".to_owned(), vec![1; 16])
        .await
        .unwrap();
    conversation.edit("What is this?".to_owned()).await.unwrap();
    conversation.send().await.unwrap();
    let blocked = conversation.state();
    conversation.detach(1).await.unwrap();
    conversation.send().await.unwrap();
    conversation.stop().await.unwrap();
    let sent = conversation.state();

    assert!(matches!(
        blocked.composer.attachments[0].progress,
        AttachmentProgress::Uploaded { .. }
    ));
    assert!(matches!(
        blocked.composer.attachments[1].progress,
        AttachmentProgress::Refused { .. }
    ));
    assert_eq!(
        blocked.send_fault,
        Some(systemprompt_mobile::ChatSendFault::AttachmentsRefused)
    );
    assert_eq!(sent.sent.len(), 1);
    assert_eq!(sent.sent[0].attachments.len(), 1);
    assert_eq!(sent.sent[0].attachments[0].size, 2048);
    assert_eq!(sent.transcript, vec![TranscriptItem::Sent { index: 0 }]);
    assert!(sent.stopped);
    assert_eq!(instance.controls()[0].command, ClientControl::Cancel);
}

#[tokio::test]
async fn the_history_lists_past_conversations_and_a_refused_open_names_its_fault() {
    let held = summary(SessionState::Completed, 3);
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(held.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let chat = phone.app.chat().unwrap();
    let history = chat.history().unwrap();

    history.refresh().await.unwrap();
    let listed = history.state();
    let refused = chat.open(ContextId::generate()).await.unwrap_err();

    assert_eq!(listed.phase, FeaturePhase::Content);
    assert!(!listed.has_more);
    assert_eq!(listed.conversations.len(), 1);
    assert_eq!(listed.conversations[0].context_id, held.context_id);
    assert_eq!(
        listed.conversations[0].status,
        ConversationStatus::Completed
    );
    assert!(
        matches!(
            refused,
            MobileError::Faulted {
                fault: FeatureFault::NotFound { .. }
            }
        ),
        "{refused:?}"
    );
}

#[tokio::test]
async fn the_history_is_filtered_by_chat() {
    let mine = summary(SessionState::Completed, 1);
    let mut theirs = summary(SessionState::Completed, 2);
    let other = AgentName::try_new("other-agent").unwrap();
    theirs.agent = other.clone();
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(mine.clone()))
        .session(SessionScript::new(theirs.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let history = phone.app.chat().unwrap().history().unwrap();

    history.filter_by_agent(Some(other.clone())).await.unwrap();
    let filtered = history.state();
    history.filter_by_agent(None).await.unwrap();

    assert_eq!(filtered.agent, Some(other));
    assert_eq!(filtered.conversations.len(), 1);
    assert_eq!(filtered.conversations[0].context_id, theirs.context_id);
    assert_eq!(history.state().agent, None);
    assert_eq!(history.state().conversations.len(), 2);
}
