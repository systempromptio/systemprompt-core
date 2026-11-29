//! [`RunList`]: the caller's runs under a filter, page by page, and
//! starting a `Remote` run, which is sent once while one is in flight.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_harness::client::core::ClientContext;
use systemprompt_harness::client::runs::{
    RunFilter, RunList as Machine, RunListAction, RunListState, Started,
};
use systemprompt_models::sessions::{
    ModeAvailability, SessionSummary, StartRemoteSessionRequest, StartRemoteSessionResponse,
};

use crate::error::MobileError;
use crate::features::{self, FeatureFault, FeaturePhase, FeatureWatch};
use crate::runs::model::without_credentials;

/// The outcome of the last start.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum RunStart {
    Started { session: StartRemoteSessionResponse },
    Refused { fault: FeatureFault },
}

/// The run list's state.
///
/// `has_next_page` says whether [`RunList::next_page`] has more to read.
/// `start_availability` is whether
/// a `Remote` run can be started from the phone and, when not, why; `None`
/// until the instance's modes have been read.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RunListSnapshot {
    pub phase: FeaturePhase,
    pub filter: RunFilter,
    pub runs: Vec<SessionSummary>,
    pub has_next_page: bool,
    pub start_availability: Option<ModeAvailability>,
    pub starting: bool,
    pub started: Option<RunStart>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// Told every state the run list reports, on a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait RunListListener: Send + Sync {
    fn changed(&self, state: RunListSnapshot);
}

/// The caller's runs.
#[derive(Debug, uniffi::Object)]
pub struct RunList {
    machine: Machine,
}

impl RunList {
    pub(crate) fn build(context: &ClientContext) -> Result<Arc<Self>, MobileError> {
        let machine = Machine::new(context).map_err(features::not_admitted)?;
        Ok(Arc::new(Self { machine }))
    }

    fn act(&self, action: RunListAction) -> impl Future<Output = Result<(), MobileError>> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await })
    }
}

#[uniffi::export]
impl RunList {
    pub fn state(&self) -> RunListSnapshot {
        snapshot(&self.machine.state())
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn RunListListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(self.machine.cell().clone(), snapshot, move |state| {
            listener.changed(state);
        })
        .await
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        self.act(RunListAction::Refresh).await
    }

    pub async fn set_filter(&self, filter: RunFilter) -> Result<(), MobileError> {
        self.act(RunListAction::SetFilter(filter)).await
    }

    pub async fn next_page(&self) -> Result<(), MobileError> {
        self.act(RunListAction::NextPage).await
    }

    pub async fn start(&self, request: StartRemoteSessionRequest) -> Result<(), MobileError> {
        without_credentials(&request.workspace)?;
        self.act(RunListAction::Start(request)).await
    }
}

fn snapshot(state: &RunListState) -> RunListSnapshot {
    RunListSnapshot {
        phase: features::phase(&state.phase),
        filter: state.filter.clone(),
        runs: state.runs.clone(),
        has_next_page: state.next_cursor.is_some(),
        start_availability: state.start_availability,
        starting: state.starting,
        started: state.started.as_ref().map(|started| match started {
            Started::Started(session) => RunStart::Started {
                session: session.clone(),
            },
            Started::Refused(fault) => RunStart::Refused {
                fault: features::fault(fault),
            },
        }),
        refreshed_at: state.refreshed_at,
    }
}
