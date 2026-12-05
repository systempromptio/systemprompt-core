//! Home: what the admitted features have to show at a glance, assembled from
//! their own machines. A feature that is not compiled in or not admitted
//! contributes nothing and its field is `None`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use systemprompt_identifiers::PhoneFeatureId;
#[cfg(feature = "client-chat")]
use systemprompt_models::AgentCard;
#[cfg(feature = "client-approvals")]
use systemprompt_models::sessions::ApprovalView;
#[cfg(feature = "client-runs")]
use systemprompt_models::sessions::{SessionState, SessionSummary};

#[cfg(feature = "client-approvals")]
use crate::client::approvals::{Approvals, ApprovalsAction};
#[cfg(feature = "client-chat")]
use crate::client::chat::{Agents, AgentsAction};
use crate::client::core::{ClientContext, Phase, StateCell, Subscription};
#[cfg(feature = "client-inbox")]
use crate::client::inbox::{Inbox, InboxAction};
#[cfg(feature = "client-runs")]
use crate::client::runs::{RunList, RunListAction};

#[derive(Debug, Clone, PartialEq)]
pub struct HomeState {
    pub phase: Phase,
    pub admitted: Vec<PhoneFeatureId>,
    pub disabled: Vec<PhoneFeatureId>,
    #[cfg(feature = "client-runs")]
    pub active_runs: Option<Vec<SessionSummary>>,
    #[cfg(feature = "client-approvals")]
    pub pending_approvals: Option<Vec<ApprovalView>>,
    #[cfg(feature = "client-chat")]
    pub agents: Option<Vec<AgentCard>>,
    #[cfg(feature = "client-inbox")]
    pub unread: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeAction {
    Refresh,
}

#[derive(Debug, Clone)]
struct Parts {
    #[cfg(feature = "client-runs")]
    runs: Option<RunList>,
    #[cfg(feature = "client-approvals")]
    approvals: Option<Approvals>,
    #[cfg(feature = "client-chat")]
    agents: Option<Agents>,
    #[cfg(feature = "client-inbox")]
    inbox: Option<Inbox>,
}

#[derive(Debug, Clone)]
pub struct Home {
    cell: StateCell<HomeState>,
    parts: Parts,
    _subscriptions: Arc<Vec<Subscription>>,
}

impl Home {
    #[must_use]
    pub fn new(context: &ClientContext) -> Self {
        let admission = context.admission();
        let cell = StateCell::new(HomeState {
            phase: Phase::Loading,
            admitted: admission.features(),
            disabled: admission.disabled(),
            #[cfg(feature = "client-runs")]
            active_runs: None,
            #[cfg(feature = "client-approvals")]
            pending_approvals: None,
            #[cfg(feature = "client-chat")]
            agents: None,
            #[cfg(feature = "client-inbox")]
            unread: None,
        });
        let parts = Parts {
            #[cfg(feature = "client-runs")]
            runs: RunList::new(context).ok(),
            #[cfg(feature = "client-approvals")]
            approvals: Approvals::new(context).ok(),
            #[cfg(feature = "client-chat")]
            agents: context
                .admission()
                .admits(&PhoneFeatureId::new(crate::client::core::features::CHAT))
                .then(|| Agents::new(context)),
            #[cfg(feature = "client-inbox")]
            inbox: Inbox::new(context).ok(),
        };
        let subscriptions = subscribe(&cell, &parts);
        let home = Self {
            cell,
            parts,
            _subscriptions: Arc::new(subscriptions),
        };
        home.cell.update(settle);
        home
    }

    #[must_use]
    pub fn state(&self) -> HomeState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<HomeState> {
        &self.cell
    }

    pub async fn act(&self, action: HomeAction) {
        match action {
            HomeAction::Refresh => {
                let refreshes: Vec<Refresh<'_>> = Vec::from([
                    #[cfg(feature = "client-runs")]
                    boxed(async {
                        if let Some(runs) = &self.parts.runs {
                            runs.act(RunListAction::Refresh).await;
                        }
                    }),
                    #[cfg(feature = "client-approvals")]
                    boxed(async {
                        if let Some(approvals) = &self.parts.approvals {
                            approvals.act(ApprovalsAction::Refresh).await;
                        }
                    }),
                    #[cfg(feature = "client-chat")]
                    boxed(async {
                        if let Some(agents) = &self.parts.agents {
                            agents.act(AgentsAction::Refresh).await;
                        }
                    }),
                    #[cfg(feature = "client-inbox")]
                    boxed(async {
                        if let Some(inbox) = &self.parts.inbox {
                            inbox.act(InboxAction::Refresh).await;
                        }
                    }),
                ]);
                futures::future::join_all(refreshes).await;
            },
        }
    }
}

type Refresh<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

fn boxed<'a>(refresh: impl Future<Output = ()> + Send + 'a) -> Refresh<'a> {
    Box::pin(refresh)
}

fn subscribe(cell: &StateCell<HomeState>, parts: &Parts) -> Vec<Subscription> {
    let mut subscriptions = Vec::new();
    #[cfg(feature = "client-runs")]
    if let Some(runs) = &parts.runs {
        let home = cell.clone();
        subscriptions.push(runs.cell().on_change(move |runs| {
            let shown = !matches!(runs.phase, Phase::Loading);
            let active: Vec<SessionSummary> = runs
                .runs
                .iter()
                .filter(|run| {
                    !matches!(
                        run.state,
                        SessionState::Completed
                            | SessionState::Failed
                            | SessionState::Cancelled
                            | SessionState::Released
                    )
                })
                .cloned()
                .collect();
            home.update(|state| {
                state.active_runs = shown.then_some(active);
                settle(state);
            });
        }));
    }
    #[cfg(feature = "client-approvals")]
    if let Some(approvals) = &parts.approvals {
        let home = cell.clone();
        subscriptions.push(approvals.cell().on_change(move |approvals| {
            let shown = !matches!(approvals.phase, Phase::Loading);
            let pending = approvals.pending.clone();
            home.update(|state| {
                state.pending_approvals = shown.then_some(pending);
                settle(state);
            });
        }));
    }
    #[cfg(feature = "client-chat")]
    if let Some(agents) = &parts.agents {
        let home = cell.clone();
        subscriptions.push(agents.cell().on_change(move |agents| {
            let shown = !matches!(agents.phase, Phase::Loading);
            let listed = agents.agents.clone();
            home.update(|state| {
                state.agents = shown.then_some(listed);
                settle(state);
            });
        }));
    }
    #[cfg(feature = "client-inbox")]
    if let Some(inbox) = &parts.inbox {
        let home = cell.clone();
        subscriptions.push(inbox.cell().on_change(move |inbox| {
            let shown = !matches!(inbox.phase, Phase::Loading);
            let unread = inbox.unread;
            home.update(|state| {
                state.unread = shown.then_some(unread);
                settle(state);
            });
        }));
    }
    subscriptions
}

fn settle(state: &mut HomeState) {
    let parts: Vec<(Option<bool>, &str)> = Vec::from([
        #[cfg(feature = "client-runs")]
        (
            state.active_runs.as_ref().map(|runs| !runs.is_empty()),
            crate::client::core::features::RUNS,
        ),
        #[cfg(feature = "client-approvals")]
        (
            state
                .pending_approvals
                .as_ref()
                .map(|pending| !pending.is_empty()),
            crate::client::core::features::APPROVALS,
        ),
        #[cfg(feature = "client-chat")]
        (
            state.agents.as_ref().map(|agents| !agents.is_empty()),
            crate::client::core::features::CHAT,
        ),
        #[cfg(feature = "client-inbox")]
        (
            state.unread.map(|unread| unread > 0),
            crate::client::core::features::INBOX,
        ),
    ]);
    let admitted: Vec<Option<bool>> = parts
        .into_iter()
        .filter(|(_, key)| {
            state
                .admitted
                .iter()
                .any(|feature| feature.as_str() == *key)
        })
        .map(|(shown, _)| shown)
        .collect();
    state.phase = if admitted.iter().any(Option::is_none) {
        Phase::Loading
    } else {
        Phase::loaded(admitted.contains(&Some(true)))
    };
}
