//! Home over the harness home machine.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_harness::client::core::ClientContext;
use systemprompt_harness::client::home::{Home as HomeMachine, HomeAction, HomeState};

use crate::app::{ClientPhase, Subscription, admitted};
use crate::error::MobileError;
use crate::runtime;
use crate::session::home::{HomeListener, HomeSnapshot};

/// Home for one signed-in session.
#[derive(Debug, uniffi::Object)]
pub struct Home {
    machine: HomeMachine,
}

impl Home {
    pub(crate) fn open(context: &ClientContext) -> Arc<Self> {
        Arc::new(Self {
            machine: HomeMachine::new(context),
        })
    }
}

#[uniffi::export]
impl Home {
    #[must_use]
    pub fn state(&self) -> HomeSnapshot {
        HomeSnapshot::from(&self.machine.state())
    }

    pub fn watch(&self, listener: Arc<dyn HomeListener>) -> Arc<Subscription> {
        Subscription::hold(
            self.machine
                .cell()
                .on_change(move |state| listener.changed(HomeSnapshot::from(state))),
        )
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        let machine = self.machine.clone();
        runtime::run(async move {
            machine.act(HomeAction::Refresh).await;
            Ok(())
        })
        .await
    }
}

impl From<&HomeState> for HomeSnapshot {
    fn from(state: &HomeState) -> Self {
        Self {
            phase: ClientPhase::from(&state.phase),
            admitted: admitted(&state.admitted),
            disabled: admitted(&state.disabled),
            #[cfg(feature = "runs")]
            active_runs: state
                .active_runs
                .as_ref()
                .map(|runs| runs.iter().map(|run| run.context_id.clone()).collect()),
            #[cfg(not(feature = "runs"))]
            active_runs: None,
            #[cfg(feature = "approvals")]
            pending_approvals: state.pending_approvals.as_ref().map(|pending| {
                pending
                    .iter()
                    .map(|approval| approval.call_id.clone())
                    .collect()
            }),
            #[cfg(not(feature = "approvals"))]
            pending_approvals: None,
            #[cfg(feature = "chat")]
            agents: state
                .agents
                .as_ref()
                .map(|agents| agents.iter().map(|agent| agent.name.clone()).collect()),
            #[cfg(not(feature = "chat"))]
            agents: None,
            #[cfg(feature = "inbox")]
            unread: state.unread,
            #[cfg(not(feature = "inbox"))]
            unread: None,
        }
    }
}
