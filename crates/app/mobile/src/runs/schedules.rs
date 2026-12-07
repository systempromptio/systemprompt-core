//! [`RunSchedules`]: the caller's schedules, and creating, editing, deleting,
//! pausing, resuming and firing one now. Opening one puts it, with its
//! prompt, in the snapshot for an edit form. A change to one schedule is sent
//! once while it is in flight. [`RunSchedules::week_runs`] reads the runs
//! each schedule started in the last seven days.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_harness::client::core::{ClientContext, Phase};
use systemprompt_harness::client::runs::{
    ScheduleChange, ScheduleNote, Schedules, SchedulesAction, SchedulesState, SchedulesView,
};
use systemprompt_identifiers::ScheduledJobId;
use systemprompt_models::sessions::{
    CreateScheduleRequest, ScheduleDetail, ScheduleSummary, StartRemoteSessionResponse,
};

use crate::error::MobileError;
use crate::features::{self, FeatureFault, FeaturePhase, FeatureWatch};
use crate::runs::model::without_credentials;
use crate::runs::week::{self, WeekRunsSnapshot};

/// The outcome of the last change to a schedule. A refusal names the
/// schedule it was for; `None` is a create.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ScheduleOutcome {
    Saved {
        schedule: ScheduledJobId,
    },
    Deleted {
        schedule: ScheduledJobId,
    },
    Fired {
        schedule: ScheduledJobId,
        run: StartRemoteSessionResponse,
    },
    Refused {
        schedule: Option<ScheduledJobId>,
        fault: FeatureFault,
    },
}

/// The schedules' state.
///
/// A `None` in `changing` is a create in flight. `opened` is the schedule
/// last opened, until it is closed, saved or deleted.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RunSchedulesSnapshot {
    pub phase: FeaturePhase,
    pub schedules: Vec<ScheduleSummary>,
    pub opened: Option<ScheduleDetail>,
    pub changing: Vec<Option<ScheduledJobId>>,
    pub last_change: Option<ScheduleOutcome>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// Told every state the schedules report, on a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait RunSchedulesListener: Send + Sync {
    fn changed(&self, state: RunSchedulesSnapshot);
}

/// The caller's schedules.
#[derive(Debug, uniffi::Object)]
pub struct RunSchedules {
    machine: Schedules,
    context: ClientContext,
}

impl RunSchedules {
    pub(crate) fn build(context: &ClientContext) -> Result<Arc<Self>, MobileError> {
        let machine = Schedules::new(context).map_err(features::not_admitted)?;
        Ok(Arc::new(Self {
            machine,
            context: context.clone(),
        }))
    }

    fn act(&self, action: SchedulesAction) -> impl Future<Output = Result<(), MobileError>> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await })
    }
}

#[uniffi::export]
impl RunSchedules {
    pub fn state(&self) -> RunSchedulesSnapshot {
        snapshot(&self.machine.state())
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn RunSchedulesListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(self.machine.cell().clone(), snapshot, move |state| {
            listener.changed(state);
        })
        .await
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        self.act(SchedulesAction::Refresh).await
    }

    pub async fn create(&self, request: CreateScheduleRequest) -> Result<(), MobileError> {
        without_credentials(&request.workspace)?;
        self.act(SchedulesAction::Create(request)).await
    }

    pub async fn update(
        &self,
        schedule: ScheduledJobId,
        request: CreateScheduleRequest,
    ) -> Result<(), MobileError> {
        without_credentials(&request.workspace)?;
        self.act(SchedulesAction::Update(schedule, request)).await
    }

    pub async fn delete(&self, schedule: ScheduledJobId) -> Result<(), MobileError> {
        self.act(SchedulesAction::Delete(schedule)).await
    }

    pub async fn open(&self, schedule: ScheduledJobId) -> Result<(), MobileError> {
        self.act(SchedulesAction::Open(schedule)).await
    }

    pub async fn close_schedule(&self) -> Result<(), MobileError> {
        self.act(SchedulesAction::Close).await
    }

    pub async fn pause(&self, schedule: ScheduledJobId) -> Result<(), MobileError> {
        self.act(SchedulesAction::Pause(schedule)).await
    }

    pub async fn resume(&self, schedule: ScheduledJobId) -> Result<(), MobileError> {
        self.act(SchedulesAction::Resume(schedule)).await
    }

    pub async fn week_runs(&self) -> Result<WeekRunsSnapshot, MobileError> {
        week::read(self.context.clone()).await
    }

    pub async fn run_now(&self, schedule: ScheduledJobId) -> Result<(), MobileError> {
        self.act(SchedulesAction::RunNow(schedule)).await
    }
}

impl From<&RunSchedulesSnapshot> for SchedulesView<FeatureFault> {
    fn from(snapshot: &RunSchedulesSnapshot) -> Self {
        let note = snapshot.last_change.as_ref().map(|change| match change {
            ScheduleOutcome::Saved { schedule } => ScheduleNote::Saved {
                schedule: schedule.clone(),
            },
            ScheduleOutcome::Deleted { schedule } => ScheduleNote::Deleted {
                schedule: schedule.clone(),
            },
            ScheduleOutcome::Fired { schedule, run } => ScheduleNote::Fired {
                schedule: schedule.clone(),
                run: run.context_id.clone(),
            },
            ScheduleOutcome::Refused { schedule, fault } => ScheduleNote::Refused {
                schedule: schedule.clone(),
                fault: fault.clone(),
            },
        });
        Self::of(
            page_phase(&snapshot.phase),
            &snapshot.schedules,
            &snapshot.changing,
            note,
            snapshot.refreshed_at,
        )
    }
}

fn page_phase(phase: &FeaturePhase) -> Phase<FeatureFault> {
    match phase {
        FeaturePhase::Loading => Phase::Loading,
        FeaturePhase::Empty => Phase::Empty,
        FeaturePhase::Content => Phase::Content,
        FeaturePhase::Stale { since, fault } => Phase::Stale {
            since: DateTime::<Utc>::from(*since),
            fault: fault.clone(),
        },
        FeaturePhase::Waiting => Phase::Waiting,
        FeaturePhase::Error { fault } => Phase::Error(fault.clone()),
    }
}

fn snapshot(state: &SchedulesState) -> RunSchedulesSnapshot {
    RunSchedulesSnapshot {
        phase: features::phase(&state.phase),
        schedules: state.schedules.clone(),
        opened: state.opened.clone(),
        changing: state.changing.clone(),
        last_change: state.last_change.as_ref().map(|change| match change {
            ScheduleChange::Saved(schedule) => ScheduleOutcome::Saved {
                schedule: schedule.clone(),
            },
            ScheduleChange::Deleted(schedule) => ScheduleOutcome::Deleted {
                schedule: schedule.clone(),
            },
            ScheduleChange::Fired { schedule, run } => ScheduleOutcome::Fired {
                schedule: schedule.clone(),
                run: run.clone(),
            },
            ScheduleChange::Refused { schedule, fault } => ScheduleOutcome::Refused {
                schedule: schedule.clone(),
                fault: features::fault(fault),
            },
        }),
        refreshed_at: state.refreshed_at,
    }
}
