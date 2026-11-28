//! Chat: the agent directory, and a conversation that streams its reply
//! assembled into one message.

use systemprompt_identifiers::{ContextId, MessageId, TaskId};
use systemprompt_mobile::{FeaturePhase, StreamPhase};
use systemprompt_models::a2a::AgentCard;
use systemprompt_models::agui::{AgUiEvent, AgUiEventBuilder, MessageRole};
use systemprompt_models::sessions::{SessionState, TurnIndex};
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
    let held = summary(SessionState::Running, 1);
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
