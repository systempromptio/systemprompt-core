//! The chat history narrowed to one chat and widened again, and a
//! conversation renamed, archived, restored and deleted.

use systemprompt_harness::client::chat::{History, HistoryAction, HistoryChange};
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

#[tokio::test]
async fn a_conversation_is_renamed_archived_restored_and_deleted() {
    let kept = summary(ExecutionMode::Remote, SessionState::Completed, 1);
    let shelved = summary(ExecutionMode::Remote, SessionState::Completed, 2);
    let id = shelved.context_id.clone();
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(kept.clone()))
        .session(SessionScript::new(shelved))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let history = History::new(&phone.context).unwrap();

    history.act(HistoryAction::Refresh).await;
    history
        .act(HistoryAction::Rename(id.clone(), "Renamed".to_owned()))
        .await;
    let renamed = history.state();
    history.act(HistoryAction::Archive(id.clone())).await;
    let archived = history.state();
    history.act(HistoryAction::ShowArchived(true)).await;
    let shelf = history.state();
    history.act(HistoryAction::Restore(id.clone())).await;
    let restored = history.state();
    history.act(HistoryAction::ShowArchived(false)).await;
    let back = history.state();
    history.act(HistoryAction::Delete(id.clone())).await;
    let deleted = history.state();

    assert_eq!(
        renamed.last_change,
        Some(HistoryChange::Renamed(id.clone()))
    );
    assert_eq!(renamed.conversations.len(), 2);
    assert!(
        renamed
            .conversations
            .iter()
            .any(|held| held.context_id == id && held.title == "Renamed")
    );
    assert_eq!(
        archived.last_change,
        Some(HistoryChange::Archived(id.clone()))
    );
    assert_eq!(archived.conversations, vec![kept.clone()]);
    assert!(shelf.archived);
    assert_eq!(shelf.conversations.len(), 1);
    assert!(shelf.conversations[0].archived);
    assert_eq!(
        restored.last_change,
        Some(HistoryChange::Restored(id.clone()))
    );
    assert_eq!(restored.phase, Phase::Empty);
    assert_eq!(back.conversations.len(), 2);
    assert_eq!(deleted.last_change, Some(HistoryChange::Deleted(id)));
    assert_eq!(deleted.conversations, vec![kept]);
    assert!(deleted.changing.is_empty());
}

#[tokio::test]
async fn deleting_a_running_conversation_is_refused_and_it_stays_listed() {
    let running = summary(ExecutionMode::Remote, SessionState::Running, 1);
    let id = running.context_id.clone();
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(running))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let history = History::new(&phone.context).unwrap();

    history.act(HistoryAction::Refresh).await;
    history.act(HistoryAction::Delete(id.clone())).await;
    let refused = history.state();

    assert!(matches!(
        refused.last_change,
        Some(HistoryChange::Refused { ref conversation, .. }) if *conversation == id
    ));
    assert_eq!(refused.conversations.len(), 1);
    assert!(refused.changing.is_empty());
}
