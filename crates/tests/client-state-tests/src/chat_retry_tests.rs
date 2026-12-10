//! A run that ends in `RUN_ERROR` after a message this conversation sent
//! records a send fault and leaves Sending; `Retry` re-sends that message
//! once under the same message id; with no fault and a finished stream
//! `Retry` does nothing.

use chrono::Utc;
use systemprompt_harness::client::chat::{
    Conversation, ConversationAction, ConversationState, SendFault, SentMessage,
};
use systemprompt_harness::client::core::{ObservedEvent, Phase, StreamPhase};
use systemprompt_identifiers::{AgentName, ContextId, MessageId};
use systemprompt_models::agui::{AgUiEventBuilder, MessageRole};
use systemprompt_models::sessions::{
    ClientControl, ClientSessionEvent, ExecutionMode, SessionCursor, SessionState, TurnIndex,
};
use systemprompt_scripted_instance::{Route, ScriptedInstance, SessionScript};

use crate::fixture::{Phone, requests_on, signed_in, summary, until};

const ASKED: &str = "And the README";
const FAILED: &str = "the session's role ended before it finished";

fn run_error() -> systemprompt_models::agui::AgUiEvent {
    AgUiEventBuilder::run_error(FAILED.to_owned(), Some("role_failed".to_owned()))
}

fn observed_run_error(seq: u64) -> ObservedEvent {
    let event = serde_json::from_value(serde_json::to_value(run_error()).expect("serializes"))
        .expect("a client event");
    ObservedEvent::from(ClientSessionEvent {
        seq: SessionCursor(seq),
        turn: TurnIndex(1),
        event,
    })
}

async fn idle_session() -> (ScriptedInstance, ContextId) {
    let held = summary(ExecutionMode::Remote, SessionState::Idle, 1);
    let context_id = held.context_id.clone();
    let message = MessageId::generate();
    let script = SessionScript::new(held)
        .event(
            TurnIndex(0),
            AgUiEventBuilder::text_message_start(message.clone(), MessageRole::Assistant),
        )
        .event(TurnIndex(0), AgUiEventBuilder::text_message_end(message));
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    (instance, context_id)
}

async fn opened(instance: &ScriptedInstance, context_id: ContextId) -> (Phone, Conversation) {
    let phone = signed_in(instance).await;
    let conversation = Conversation::open(&phone.context, context_id)
        .await
        .unwrap()
        .unwrap();
    until(conversation.cell(), |state| {
        matches!(state.stream, StreamPhase::Ended(_))
    })
    .await;
    (phone, conversation)
}

fn steer_ids(instance: &ScriptedInstance) -> Vec<MessageId> {
    instance
        .controls()
        .into_iter()
        .filter_map(|control| match control.command {
            ClientControl::Steer { message_id, .. } => Some(message_id),
            _ => None,
        })
        .collect()
}

fn steers(instance: &ScriptedInstance) -> Vec<String> {
    instance
        .controls()
        .into_iter()
        .filter_map(|control| match control.command {
            ClientControl::Steer { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn a_run_error_after_a_send_leaves_sending_and_names_the_fault() {
    let mut state = ConversationState::new(AgentName::new("assistant"), None, Phase::Content);
    state.sent.push(SentMessage {
        message_id: MessageId::generate(),
        text: ASKED.to_owned(),
        attachments: Vec::new(),
        at: Utc::now(),
    });
    state.sending = true;
    state.absorb(&observed_run_error(1));
    state.absorb(&observed_run_error(1));

    assert!(!state.sending);
    assert_eq!(
        state.send_fault,
        Some(SendFault::RunFailed {
            message: FAILED.to_owned()
        })
    );
    assert_eq!(state.events.len(), 1, "the cursor keeps each event once");
}

#[test]
fn a_run_error_in_the_history_before_any_send_records_no_fault() {
    let mut state = ConversationState::new(AgentName::new("assistant"), None, Phase::Loading);
    state.absorb(&observed_run_error(1));

    assert_eq!(state.send_fault, None);
}

#[tokio::test]
async fn retry_re_sends_the_failed_message_exactly_once() {
    let (instance, context_id) = idle_session().await;
    let (_phone, conversation) = opened(&instance, context_id.clone()).await;
    assert!(instance.append_event(&context_id, TurnIndex(1), run_error()));

    conversation
        .act(ConversationAction::Edit(ASKED.to_owned()))
        .await;
    conversation.act(ConversationAction::Send).await;
    let failed = until(conversation.cell(), |state| {
        matches!(state.send_fault, Some(SendFault::RunFailed { .. }))
    })
    .await;
    assert!(!failed.sending);
    assert_eq!(failed.sent.len(), 1);
    assert_eq!(steers(&instance), vec![ASKED.to_owned()]);

    conversation.act(ConversationAction::Retry).await;
    let resent = conversation.state();
    assert_eq!(resent.send_fault, None);
    assert!(!resent.sending);
    assert_eq!(resent.control_fault, None);
    assert_eq!(resent.sent.len(), 1, "the re-send is the same message");
    assert_eq!(steers(&instance), vec![ASKED.to_owned(), ASKED.to_owned()]);
    let keys = steer_ids(&instance);
    assert_eq!(
        keys[0], keys[1],
        "the re-send carries the failed message's key"
    );
    assert_eq!(resent.sent[0].message_id, keys[0]);

    until(conversation.cell(), |state| {
        matches!(state.stream, StreamPhase::Ended(_))
    })
    .await;
    conversation.act(ConversationAction::Retry).await;
    assert_eq!(
        steers(&instance).len(),
        2,
        "a second Retry with no fault sends nothing"
    );
}

#[tokio::test]
async fn retry_with_no_fault_after_a_finished_stream_does_nothing() {
    let (instance, context_id) = idle_session().await;
    let (_phone, conversation) = opened(&instance, context_id).await;
    let before = conversation.state();
    assert_eq!(before.send_fault, None);
    let requests = requests_on(&instance, Route::Sessions).len();

    conversation.act(ConversationAction::Retry).await;

    assert!(instance.controls().is_empty());
    assert_eq!(requests_on(&instance, Route::Sessions).len(), requests);
    assert_eq!(conversation.state().send_fault, None);
}

fn steer_agents(instance: &ScriptedInstance) -> Vec<Option<AgentName>> {
    instance
        .controls()
        .into_iter()
        .filter_map(|control| match control.command {
            ClientControl::Steer { agent, .. } => Some(agent),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_steer_names_the_agent_set_and_none_once_it_is_cleared() {
    let (instance, context_id) = idle_session().await;
    let (_phone, conversation) = opened(&instance, context_id).await;
    conversation
        .act(ConversationAction::Agent(Some(AgentName::new("plan"))))
        .await;
    conversation
        .act(ConversationAction::Edit(ASKED.to_owned()))
        .await;
    conversation.act(ConversationAction::Send).await;
    conversation.act(ConversationAction::Agent(None)).await;
    conversation
        .act(ConversationAction::Edit("Now build it".to_owned()))
        .await;
    conversation.act(ConversationAction::Send).await;

    assert_eq!(
        steer_agents(&instance),
        vec![Some(AgentName::new("plan")), None]
    );
}

fn steer_resume_agents(instance: &ScriptedInstance) -> Vec<Option<AgentName>> {
    instance
        .controls()
        .into_iter()
        .filter_map(|control| match control.command {
            ClientControl::Steer { resume_agent, .. } => Some(resume_agent),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_steer_names_the_resume_agent_set_and_none_once_it_is_cleared() {
    let (instance, context_id) = idle_session().await;
    let (_phone, conversation) = opened(&instance, context_id).await;
    conversation
        .act(ConversationAction::ResumeAgent(Some(AgentName::new(
            "developer_agent",
        ))))
        .await;
    conversation
        .act(ConversationAction::Edit(ASKED.to_owned()))
        .await;
    conversation.act(ConversationAction::Send).await;
    conversation
        .act(ConversationAction::ResumeAgent(None))
        .await;
    conversation
        .act(ConversationAction::Edit("Now build it".to_owned()))
        .await;
    conversation.act(ConversationAction::Send).await;

    assert_eq!(
        steer_resume_agents(&instance),
        vec![Some(AgentName::new("developer_agent")), None]
    );
}

#[tokio::test]
async fn a_start_names_the_resume_agent_while_it_is_set() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let conversation = Conversation::start(&phone.context, AgentName::new("plan")).unwrap();
    conversation
        .act(ConversationAction::ResumeAgent(Some(AgentName::new(
            "developer_agent",
        ))))
        .await;
    conversation
        .act(ConversationAction::Edit(ASKED.to_owned()))
        .await;
    conversation.act(ConversationAction::Send).await;

    let start = requests_on(&instance, Route::Sessions)
        .into_iter()
        .find(|record| record.method == "POST")
        .expect("the session was started");
    let body = start.body.json().unwrap();
    assert_eq!(body["agent"], "plan");
    assert_eq!(body["resume_agent"], "developer_agent");
}

#[tokio::test]
async fn a_steer_carries_the_conversations_activation_list() {
    let (instance, context_id) = idle_session().await;
    let (_phone, conversation) = opened(&instance, context_id).await;
    conversation
        .act(ConversationAction::Activate(vec![
            "systemprompt_crm_*".to_owned(),
        ]))
        .await;
    conversation
        .act(ConversationAction::Edit(ASKED.to_owned()))
        .await;
    conversation.act(ConversationAction::Send).await;

    let activations: Vec<Vec<String>> = instance
        .controls()
        .into_iter()
        .filter_map(|control| match control.command {
            ClientControl::Steer { activate, .. } => Some(activate),
            _ => None,
        })
        .collect();
    assert_eq!(activations, vec![vec!["systemprompt_crm_*".to_owned()]]);
}
