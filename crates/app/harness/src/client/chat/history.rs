//! [`History`]: the caller's past conversations, newest first, page by
//! page, from the instance's session list. Any of them reopens with
//! [`super::Conversation::open`] on its `context_id`.
//!
//! The session record is the one list every client renders: it names each
//! session's agent, title, state and pending approvals, and holds sessions
//! of every mode, so a conversation started on the desktop is listed too.
//!
//! [`HistoryAction::FilterByAgent`] narrows the list to one chat. The
//! session list takes no agent filter, so each page read is narrowed here:
//! a filtered page can hold fewer than a page of conversations, or none
//! while `next_cursor` still names a later page.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::AgentName;
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::sessions::{SessionListQuery, SessionSummary};

use crate::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell};

const PAGE: u32 = 25;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryState {
    pub phase: Phase,
    pub agent: Option<AgentName>,
    pub conversations: Vec<SessionSummary>,
    pub next_cursor: Option<String>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryAction {
    Refresh,
    NextPage,
    FilterByAgent(Option<AgentName>),
}

#[derive(Debug, Clone)]
pub struct History {
    cell: StateCell<HistoryState>,
    context: ClientContext,
}

impl History {
    pub fn new(context: &ClientContext) -> Result<Self, NotAdmitted> {
        context.require(PhoneFeature::Chat)?;
        Ok(Self {
            cell: StateCell::new(HistoryState {
                phase: Phase::Loading,
                agent: None,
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
                self.cell.update(|state| {
                    state.agent = agent;
                    state.conversations.clear();
                    state.next_cursor = None;
                    state.refreshed_at = None;
                    state.phase = Phase::Loading;
                });
                self.load(None).await;
            },
        }
    }

    async fn load(&self, cursor: Option<String>) {
        let appending = cursor.is_some();
        let agent = self.state().agent;
        let query = SessionListQuery {
            cursor,
            limit: Some(PAGE),
            ..SessionListQuery::default()
        };
        match self.context.phone().list_sessions(&query).await {
            Ok(page) => {
                let now = self.context.now();
                self.cell.update(|state| {
                    if state.agent != agent {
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
