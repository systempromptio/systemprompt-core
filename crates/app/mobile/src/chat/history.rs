//! [`ChatHistory`]: the caller's past conversations, newest first, page by
//! page, of every chat or of one ([`ChatHistory::filter_by_agent`]); each
//! reopens with `Chat::open` on its `context_id`. A filtered page can hold
//! fewer conversations than a page, or none while `has_more` is set.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_harness::client::chat::{History, HistoryAction, HistoryState};
use systemprompt_harness::client::core::ClientContext;
use systemprompt_identifiers::{AgentName, ContextId};
use systemprompt_models::sessions::{SessionState, SessionSummary};

use crate::error::MobileError;
use crate::features::{self, FeaturePhase, FeatureWatch};

/// Where a past conversation's session is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ConversationStatus {
    Running,
    AwaitingApproval,
    Idle,
    Offline,
    Completed,
    Failed,
    Cancelled,
}

/// One past conversation, as the instance's session record lists it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PastConversation {
    pub context_id: ContextId,
    pub title: String,
    pub agent: AgentName,
    pub status: ConversationStatus,
    pub pending_approvals: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// The history's state: `has_more` says `next_page` would load more.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatHistorySnapshot {
    pub phase: FeaturePhase,
    pub agent: Option<AgentName>,
    pub conversations: Vec<PastConversation>,
    pub has_more: bool,
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// Told every state the history reports, on a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait ChatHistoryListener: Send + Sync {
    fn changed(&self, state: ChatHistorySnapshot);
}

/// The caller's past conversations.
#[derive(Debug, uniffi::Object)]
pub struct ChatHistory {
    machine: History,
}

impl ChatHistory {
    pub(crate) fn build(context: &ClientContext) -> Result<Arc<Self>, MobileError> {
        let machine = History::new(context).map_err(features::not_admitted)?;
        Ok(Arc::new(Self { machine }))
    }

    fn act(&self, action: HistoryAction) -> impl Future<Output = Result<(), MobileError>> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await })
    }
}

#[uniffi::export]
impl ChatHistory {
    pub fn state(&self) -> ChatHistorySnapshot {
        snapshot(&self.machine.state())
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn ChatHistoryListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(self.machine.cell().clone(), snapshot, move |state| {
            listener.changed(state);
        })
        .await
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        self.act(HistoryAction::Refresh).await
    }

    pub async fn next_page(&self) -> Result<(), MobileError> {
        self.act(HistoryAction::NextPage).await
    }

    pub async fn filter_by_agent(&self, agent: Option<AgentName>) -> Result<(), MobileError> {
        self.act(HistoryAction::FilterByAgent(agent)).await
    }
}

fn snapshot(state: &HistoryState) -> ChatHistorySnapshot {
    ChatHistorySnapshot {
        phase: features::phase(&state.phase),
        agent: state.agent.clone(),
        conversations: state.conversations.iter().map(past).collect(),
        has_more: state.next_cursor.is_some(),
        refreshed_at: state.refreshed_at,
    }
}

fn past(summary: &SessionSummary) -> PastConversation {
    PastConversation {
        context_id: summary.context_id.clone(),
        title: summary.title.clone(),
        agent: summary.agent.clone(),
        status: match summary.state {
            SessionState::Running => ConversationStatus::Running,
            SessionState::AwaitingApproval => ConversationStatus::AwaitingApproval,
            SessionState::Idle => ConversationStatus::Idle,
            SessionState::Offline => ConversationStatus::Offline,
            SessionState::Completed => ConversationStatus::Completed,
            SessionState::Failed => ConversationStatus::Failed,
            SessionState::Cancelled => ConversationStatus::Cancelled,
        },
        pending_approvals: summary.pending_approvals,
        created_at: summary.created_at,
        updated_at: summary.updated_at,
    }
}
