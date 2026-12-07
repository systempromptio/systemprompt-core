//! [`History`]: the caller's past conversations, newest first, page by
//! page, from the instance's session list. Any of them reopens with
//! [`super::Conversation::open`] on its `context_id`.
//!
//! The session record is the one list every client renders: it names each
//! session's agent, title, state and pending approvals, and holds sessions
//! of every mode, so a conversation started on the desktop is listed too.
//! It asks for conversations only: the runs a schedule started are not
//! conversations the caller had, and are listed by `RunList`.
//!
//! [`HistoryAction::FilterByAgent`] narrows the list to one chat. The
//! session list takes no agent filter, so each page read is narrowed here:
//! a filtered page can hold fewer than a page of conversations, or none
//! while `next_cursor` still names a later page.
//!
//! A conversation is renamed, archived, restored and deleted here. A change
//! to one conversation is sent once while it is in flight; when it lands the
//! list is changed in place, so the pages already read are kept. The list
//! shows the conversations that are not archived, or with
//! [`HistoryAction::ShowArchived`] the ones that are.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_client::PhoneError;
use systemprompt_identifiers::{AgentName, ContextId, PhoneFeatureId};
use systemprompt_models::sessions::{SessionListQuery, SessionOrigin, SessionSummary};

use crate::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell, features};

const PAGE: u32 = 25;

/// The outcome of the last change to a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryChange {
    Renamed(ContextId),
    Archived(ContextId),
    Restored(ContextId),
    Deleted(ContextId),
    Refused {
        conversation: ContextId,
        fault: Box<Fault>,
    },
}

impl HistoryChange {
    #[must_use]
    pub const fn conversation(&self) -> &ContextId {
        match self {
            Self::Renamed(id) | Self::Archived(id) | Self::Restored(id) | Self::Deleted(id) => id,
            Self::Refused { conversation, .. } => conversation,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryState {
    pub phase: Phase,
    pub agent: Option<AgentName>,
    pub archived: bool,
    pub changing: Vec<ContextId>,
    pub last_change: Option<HistoryChange>,
    pub conversations: Vec<SessionSummary>,
    pub next_cursor: Option<String>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryAction {
    Refresh,
    NextPage,
    FilterByAgent(Option<AgentName>),
    ShowArchived(bool),
    Rename(ContextId, String),
    Archive(ContextId),
    Restore(ContextId),
    Delete(ContextId),
}

#[derive(Debug, Clone)]
pub struct History {
    cell: StateCell<HistoryState>,
    context: ClientContext,
}

impl History {
    pub fn new(context: &ClientContext) -> Result<Self, NotAdmitted> {
        context.require(&PhoneFeatureId::new(features::CHAT))?;
        Ok(Self {
            cell: StateCell::new(HistoryState {
                phase: Phase::Loading,
                agent: None,
                archived: false,
                changing: Vec::new(),
                last_change: None,
                conversations: Vec::new(),
                next_cursor: None,
                refreshed_at: None,
            }),
            context: context.clone(),
        })
    }

    #[must_use]
    pub fn state(&self) -> HistoryState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<HistoryState> {
        &self.cell
    }

    pub async fn act(&self, action: HistoryAction) {
        if self.context.is_revoked() {
            return self
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            HistoryAction::Refresh => self.load(None).await,
            HistoryAction::NextPage => {
                if let Some(cursor) = self.state().next_cursor {
                    self.load(Some(cursor)).await;
                }
            },
            HistoryAction::FilterByAgent(agent) => {
                self.relist(|state| state.agent = agent).await;
            },
            HistoryAction::ShowArchived(archived) => {
                self.relist(|state| state.archived = archived).await;
            },
            HistoryAction::Rename(id, title) => self.rename(id, &title).await,
            HistoryAction::Archive(id) => self.set_archived(id, true).await,
            HistoryAction::Restore(id) => self.set_archived(id, false).await,
            HistoryAction::Delete(id) => self.delete(id).await,
        }
    }

    async fn relist(&self, narrow: impl FnOnce(&mut HistoryState)) {
        self.cell.update(|state| {
            narrow(state);
            state.conversations.clear();
            state.next_cursor = None;
            state.refreshed_at = None;
            state.phase = Phase::Loading;
        });
        self.load(None).await;
    }

    fn begin(&self, id: &ContextId) -> bool {
        let mut fresh = false;
        self.cell.update(|state| {
            if !state.changing.contains(id) {
                state.changing.push(id.clone());
                fresh = true;
            }
        });
        fresh
    }

    fn settle(&self, change: HistoryChange, renamed: Option<SessionSummary>) {
        self.cell.update(|state| {
            let id = change.conversation();
            state.changing.retain(|held| held != id);
            match (&change, renamed) {
                (HistoryChange::Refused { .. }, _) => {},
                (_, Some(summary)) => {
                    if let Some(held) = state
                        .conversations
                        .iter_mut()
                        .find(|held| held.context_id == *id)
                    {
                        *held = summary;
                    }
                },
                (_, None) => {
                    state.conversations.retain(|held| held.context_id != *id);
                    if state.phase == Phase::Content {
                        state.phase = Phase::loaded(!state.conversations.is_empty());
                    }
                },
            }
            state.last_change = Some(change);
        });
    }

    fn refused(&self, conversation: ContextId, error: &PhoneError) -> HistoryChange {
        HistoryChange::Refused {
            conversation,
            fault: Box::new(self.context.fault(error)),
        }
    }

    async fn rename(&self, id: ContextId, title: &str) {
        if !self.begin(&id) {
            return;
        }
        match self.context.phone().rename_session(&id, title).await {
            Ok(summary) => self.settle(HistoryChange::Renamed(id), Some(summary)),
            Err(error) => self.settle(self.refused(id, &error), None),
        }
    }

    async fn set_archived(&self, id: ContextId, archived: bool) {
        if !self.begin(&id) {
            return;
        }
        let answer = self
            .context
            .phone()
            .set_session_archived(&id, archived)
            .await;
        let change = match answer {
            Ok(_summary) if archived => HistoryChange::Archived(id),
            Ok(_summary) => HistoryChange::Restored(id),
            Err(error) => self.refused(id, &error),
        };
        self.settle(change, None);
    }

    async fn delete(&self, id: ContextId) {
        if !self.begin(&id) {
            return;
        }
        let change = match self.context.phone().delete_session(&id).await {
            Ok(()) => HistoryChange::Deleted(id),
            Err(error) => self.refused(id, &error),
        };
        self.settle(change, None);
    }

    async fn load(&self, cursor: Option<String>) {
        let appending = cursor.is_some();
        let HistoryState {
            agent, archived, ..
        } = self.state();
        let query = SessionListQuery {
            archived,
            cursor,
            limit: Some(PAGE),
            origin: Some(SessionOrigin::Conversation),
            ..SessionListQuery::default()
        };
        match self.context.phone().list_sessions(&query).await {
            Ok(page) => {
                let now = self.context.now();
                self.cell.update(|state| {
                    if state.agent != agent || state.archived != archived {
                        return;
                    }
                    let matching = page.sessions.into_iter().filter(|summary| {
                        agent.as_ref().is_none_or(|wanted| summary.agent == *wanted)
                    });
                    if appending {
                        state.conversations.extend(matching);
                    } else {
                        state.conversations = matching.collect();
                    }
                    state.next_cursor = page.next_cursor;
                    state.refreshed_at = Some(now);
                    state.phase = Phase::loaded(!state.conversations.is_empty());
                });
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell
                    .update(|state| state.phase = Phase::failed(fault, state.refreshed_at));
            },
        }
    }
}
