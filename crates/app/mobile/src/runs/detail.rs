//! [`RunDetail`]: one run's summary, its live events in order with no
//! duplicate and no gap, its outputs (the tool results, in order), and
//! cancelling or steering it. A cancel is sent once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_harness::client::core::ClientContext;
use systemprompt_harness::client::runs::{Run, RunAction, RunState};
use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::SessionSummary;

use crate::error::MobileError;
use crate::features::{self, FeatureFault, FeaturePhase, FeatureWatch, SessionEvent, StreamPhase};
use crate::runtime;

/// One run's state.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RunDetailSnapshot {
    pub phase: FeaturePhase,
    pub context_id: ContextId,
    pub summary: Option<SessionSummary>,
    pub events: Vec<SessionEvent>,
    pub stream: StreamPhase,
    pub outputs: Vec<SessionEvent>,
    pub cancelling: bool,
    pub control_fault: Option<FeatureFault>,
}

/// Told every state the run reports, on a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait RunDetailListener: Send + Sync {
    fn changed(&self, state: RunDetailSnapshot);
}

/// One run, followed while this is held.
#[derive(Debug, uniffi::Object)]
pub struct RunDetail {
    machine: Run,
}

impl RunDetail {
    pub(crate) async fn open(
        context: ClientContext,
        context_id: ContextId,
    ) -> Result<Arc<Self>, MobileError> {
        runtime::run(async move {
            let machine = Run::open(&context, context_id)
                .await
                .map_err(features::not_admitted)?;
            Ok(Arc::new(Self { machine }))
        })
        .await
    }

    fn act(&self, action: RunAction) -> impl Future<Output = Result<(), MobileError>> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await })
    }
}

#[uniffi::export]
impl RunDetail {
    pub fn state(&self) -> RunDetailSnapshot {
        snapshot(&self.machine.state())
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn RunDetailListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(self.machine.cell().clone(), snapshot, move |state| {
            listener.changed(state);
        })
        .await
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        self.act(RunAction::Refresh).await
    }

    pub async fn cancel(&self) -> Result<(), MobileError> {
        self.act(RunAction::Cancel).await
    }

    pub async fn steer(&self, text: String) -> Result<(), MobileError> {
        self.act(RunAction::Steer(text)).await
    }
}

fn snapshot(state: &RunState) -> RunDetailSnapshot {
    RunDetailSnapshot {
        phase: features::phase(&state.phase),
        context_id: state.context_id.clone(),
        summary: state.summary.clone(),
        events: features::events(&state.events),
        stream: features::stream_phase(&state.stream),
        outputs: features::events(&state.outputs),
        cancelling: state.cancelling,
        control_fault: state.control_fault.as_ref().map(features::fault),
    }
}
