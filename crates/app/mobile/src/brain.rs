//! The brain slice: the organisation's facts and the proposals awaiting a
//! decision ([`Brain`]).
//!
//! A Rust host drives it: the state is the brain screen's own models
//! ([`BrainState`]: the fact listing, the open fact with its timeline and
//! why-view, the proposal inbox), the same a desktop draws, and none of it
//! crosses the generated binding. No feature of the phone member policy
//! names the brain, so [`App::brain`] stands on the signed-in session alone;
//! a brain the instance has not enabled reports `BrainFailure::Disabled`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_harness::client::brain::{Brain as Machine, BrainAction, BrainState};

use crate::app::App;
use crate::error::MobileError;
use crate::features::{self, FeatureWatch};

/// The brain of the signed-in instance.
#[derive(Debug)]
pub struct Brain {
    machine: Machine,
}

impl App {
    pub fn brain(&self) -> Result<Arc<Brain>, MobileError> {
        let context = self.signed_in()?.context()?;
        Ok(Arc::new(Brain {
            machine: Machine::new(features::live(&context)?),
        }))
    }
}

impl Brain {
    #[must_use]
    pub fn state(&self) -> BrainState {
        self.machine.state()
    }

    pub async fn watch(
        &self,
        listener: impl Fn(BrainState) + Send + Sync + 'static,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(self.machine.cell().clone(), BrainState::clone, listener).await
    }

    pub async fn act(&self, action: BrainAction) -> Result<(), MobileError> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await }).await
    }
}
