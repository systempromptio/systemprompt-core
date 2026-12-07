//! [`RunList`]: the caller's runs under a filter, page by page, and
//! starting a `Remote` run.
//!
//! A start is queued once: a second start while one is in flight sends
//! nothing. The modes the instance offers this surface decide whether a
//! start is offered at all: `start_availability` is the instance's answer
//! for `Remote` on the phone, with the reason when it is unavailable, and
//! `Unavailable { NotEnabledOnThisInstance }` when the instance offers no
//! `Remote` mode at all.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{PhoneFeatureId, ScheduledJobId};
use systemprompt_models::sessions::{
    ClientSurface, ExecutionMode, ModeAvailability, ModeUnavailable, SessionListQuery,
    SessionOrigin, SessionState, SessionSummary, StartRemoteSessionRequest,
    StartRemoteSessionResponse,
};

use crate::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell, features};

const PAGE: u32 = 25;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunFilter {
    pub states: Vec<SessionState>,
    pub modes: Vec<ExecutionMode>,
    pub schedule: Option<ScheduledJobId>,
    pub origin: Option<SessionOrigin>,
}

/// The outcome of the last start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Started {
    Started(StartRemoteSessionResponse),
    Refused(Fault),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunListState {
    pub phase: Phase,
    pub filter: RunFilter,
    pub runs: Vec<SessionSummary>,
    pub next_cursor: Option<String>,
    pub start_availability: Option<ModeAvailability>,
    pub starting: bool,
    pub started: Option<Started>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunListAction {
    Refresh,
    SetFilter(RunFilter),
    NextPage,
    Start(StartRemoteSessionRequest),
}

#[derive(Debug, Clone)]
pub struct RunList {
    cell: StateCell<RunListState>,
    context: ClientContext,
}

impl RunList {
    pub fn new(context: &ClientContext) -> Result<Self, NotAdmitted> {
        context.require(&PhoneFeatureId::new(features::RUNS))?;
        Ok(Self {
            cell: StateCell::new(RunListState {
                phase: Phase::Loading,
                filter: RunFilter::default(),
                runs: Vec::new(),
                next_cursor: None,
                start_availability: None,
                starting: false,
                started: None,
                refreshed_at: None,
            }),
            context: context.clone(),
        })
    }

    #[must_use]
    pub fn state(&self) -> RunListState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<RunListState> {
        &self.cell
    }

    pub async fn act(&self, action: RunListAction) {
        if self.context.is_revoked() {
            return self
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            RunListAction::Refresh => self.load(None).await,
            RunListAction::SetFilter(filter) => {
                self.cell.update(|state| {
                    state.filter = filter;
                    state.runs.clear();
                    state.next_cursor = None;
                    state.refreshed_at = None;
                    state.phase = Phase::Loading;
                });
                self.load(None).await;
            },
            RunListAction::NextPage => {
                if let Some(cursor) = self.state().next_cursor {
                    self.load(Some(cursor)).await;
                }
            },
            RunListAction::Start(request) => self.start(request).await,
        }
    }

    async fn load(&self, cursor: Option<String>) {
        if self.state().start_availability.is_none() {
            self.read_modes().await;
        }
        let filter = self.state().filter;
        let appending = cursor.is_some();
        let query = SessionListQuery {
            states: filter.states.clone(),
            modes: filter.modes.clone(),
            archived: false,
            cursor,
            limit: Some(PAGE),
            schedule: filter.schedule.clone(),
            origin: filter.origin,
        };
        match self.context.phone().list_sessions(&query).await {
            Ok(page) => {
                let now = self.context.now();
                self.cell.update(|state| {
                    if state.filter != filter {
                        return;
                    }
                    if appending {
                        state.runs.extend(page.sessions);
                    } else {
                        state.runs = page.sessions;
                    }
                    state.next_cursor = page.next_cursor;
                    state.refreshed_at = Some(now);
                    state.phase = Phase::loaded(!state.runs.is_empty());
                });
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell
                    .update(|state| state.phase = Phase::failed(fault, state.refreshed_at));
            },
        }
    }

    async fn read_modes(&self) {
        if let Ok(report) = self
            .context
            .phone()
            .session_modes(ClientSurface::Phone)
            .await
        {
            let remote = report
                .modes
                .iter()
                .find(|offer| offer.mode == ExecutionMode::Remote)
                .map_or(
                    ModeAvailability::Unavailable {
                        reason: ModeUnavailable::NotEnabledOnThisInstance,
                    },
                    |offer| offer.availability,
                );
            self.cell
                .update(|state| state.start_availability = Some(remote));
        }
    }

    async fn start(&self, request: StartRemoteSessionRequest) {
        let mut send = false;
        self.cell.update(|state| {
            if !state.starting {
                state.starting = true;
                state.started = None;
                send = true;
            }
        });
        if !send {
            return;
        }
        let answer = self.context.phone().start_remote_session(&request).await;
        let started = match answer {
            Ok(response) => Started::Started(response),
            Err(error) => Started::Refused(self.context.fault(&error)),
        };
        self.cell.update(|state| {
            state.starting = false;
            state.started = Some(started);
        });
        if matches!(self.state().started, Some(Started::Started(_))) {
            self.load(None).await;
        }
    }
}
