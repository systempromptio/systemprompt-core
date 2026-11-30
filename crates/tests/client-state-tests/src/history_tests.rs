//! The chat history narrowed to one chat and widened again.

use systemprompt_harness::client::chat::{History, HistoryAction};
use systemprompt_harness::client::core::Phase;
use systemprompt_identifiers::AgentName;
use systemprompt_models::sessions::{ExecutionMode, SessionState};
use systemprompt_scripted_instance::{ScriptedInstance, SessionScript};

use crate::fixture::{agent, signed_in, summary};

#[tokio::test]
async fn the_history_is_filtered_by_chat_and_unfiltered_again() {
    let other = AgentName::try_new("other-agent").unwrap();
    let mine = summary(ExecutionMode::Remote, SessionState::Completed, 1);
    let mut theirs = summary(ExecutionMode::Remote, SessionState::Completed, 2);
    theirs.agent = other.clone();
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(mine.clone()))
        .session(SessionScript::new(theirs.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let history = History::new(&phone.context).unwrap();

    history.act(HistoryAction::Refresh).await;
    let every = history.state();
    history
        .act(HistoryAction::FilterByAgent(Some(other.clone())))
        .await;
    let filtered = history.state();
    history
        .act(HistoryAction::FilterByAgent(Some(
            AgentName::try_new("nobody").unwrap(),
        )))
        .await;
    let none = history.state();
    history.act(HistoryAction::FilterByAgent(None)).await;

    assert_eq!(every.conversations.len(), 2);
    assert_eq!(filtered.agent, Some(other));
    assert_eq!(filtered.conversations, vec![theirs]);
    assert_eq!(none.phase, Phase::Empty);
    assert!(none.conversations.is_empty());
    assert_eq!(history.state().agent, None);
    assert_eq!(history.state().conversations.len(), 2);
    assert_eq!(history.state().conversations[0].agent, agent());
}
