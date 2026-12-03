//! Home over the harness home machine.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_harness::client::core::ClientContext;
use systemprompt_harness::client::home::{Home as HomeMachine, HomeAction, HomeState};

use crate::error::MobileError;
use crate::features::{self, FeatureWatch};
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

    pub async fn watch(
        &self,
        listener: Arc<dyn HomeListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(
            self.machine.cell().clone(),
            |state: &HomeState| HomeSnapshot::from(state),
            move |state| {
                listener.changed(state);
            },
        )
        .await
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
            phase: features::phase(&state.phase),
            admitted: features::built(state.admitted.clone()),
            disabled: features::built(state.disabled.clone()),
            #[cfg(feature = "runs")]
            active_runs: state.active_runs.clone(),
            #[cfg(feature = "approvals")]
            pending_approvals: state.pending_approvals.clone(),
            #[cfg(feature = "chat")]
            agents: state
                .agents
                .as_ref()
                .map(|agents| agents.iter().map(crate::agents::profile).collect()),
            #[cfg(feature = "inbox")]
            unread: state.unread,
        }
    }
}
