//! [`Schedules`]: the caller's schedules, and creating, editing, deleting,
//! pausing, resuming and firing one now. Opening one reads it with its
//! prompt, which is what an edit form starts from. A fired schedule starts a
//! `Remote` run, which the run list then shows.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_client::PhoneError;
use systemprompt_identifiers::ScheduledJobId;
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::sessions::{
    CreateScheduleRequest, ScheduleDetail, ScheduleSummary, StartRemoteSessionResponse,
    UpdateScheduleRequest,
};
use systemprompt_screens::schedules::{ScheduleNote, SchedulesView};

use crate::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell};

/// The outcome of the last change. A refusal names the schedule it was
/// for: `None` is a create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleChange {
    Saved(ScheduledJobId),
    Deleted(ScheduledJobId),
    Fired {
        schedule: ScheduledJobId,
        run: StartRemoteSessionResponse,
    },
    Refused {
        schedule: Option<ScheduledJobId>,
        fault: Fault,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulesState {
    pub phase: Phase,
    pub schedules: Vec<ScheduleSummary>,
    pub opened: Option<ScheduleDetail>,
    pub changing: Vec<Option<ScheduledJobId>>,
    pub last_change: Option<ScheduleChange>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

impl SchedulesState {
    #[must_use]
    pub fn view(&self) -> SchedulesView<Fault> {
        let note = self.last_change.as_ref().map(|change| match change {
            ScheduleChange::Saved(schedule) => ScheduleNote::Saved {
                schedule: schedule.clone(),
            },
            ScheduleChange::Deleted(schedule) => ScheduleNote::Deleted {
                schedule: schedule.clone(),
            },
            ScheduleChange::Fired { schedule, run } => ScheduleNote::Fired {
                schedule: schedule.clone(),
                run: run.context_id.clone(),
            },
            ScheduleChange::Refused { schedule, fault } => ScheduleNote::Refused {
                schedule: schedule.clone(),
                fault: fault.clone(),
            },
        });
        SchedulesView::of(
            self.phase.clone(),
            &self.schedules,
            &self.changing,
            note,
            self.refreshed_at,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchedulesAction {
    Refresh,
    Create(CreateScheduleRequest),
    Update(ScheduledJobId, UpdateScheduleRequest),
    Delete(ScheduledJobId),
    Open(ScheduledJobId),
    Close,
    Pause(ScheduledJobId),
    Resume(ScheduledJobId),
    RunNow(ScheduledJobId),
}

#[derive(Debug, Clone)]
pub struct Schedules {
    cell: StateCell<SchedulesState>,
    context: ClientContext,
}

impl Schedules {
    pub fn new(context: &ClientContext) -> Result<Self, NotAdmitted> {
        context.require(PhoneFeature::Runs)?;
        Ok(Self {
            cell: StateCell::new(SchedulesState {
                phase: Phase::Loading,
                schedules: Vec::new(),
                opened: None,
                changing: Vec::new(),
                last_change: None,
                refreshed_at: None,
            }),
            context: context.clone(),
        })
    }

    #[must_use]
    pub fn state(&self) -> SchedulesState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<SchedulesState> {
        &self.cell
    }

    pub async fn act(&self, action: SchedulesAction) {
        if self.context.is_revoked() {
            return self
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        let phone = self.context.phone();
        let (target, change) = match action {
            SchedulesAction::Refresh => return self.refresh().await,
            SchedulesAction::Open(id) => return self.open(id).await,
            SchedulesAction::Close => return self.cell.update(|state| state.opened = None),
            SchedulesAction::Create(request) => {
                if !self.begin(None) {
                    return;
                }
                (
                    None,
                    phone.create_schedule(&request).await.map(Changed::Saved),
                )
            },
            SchedulesAction::Update(id, request) => {
                if !self.begin(Some(id.clone())) {
                    return;
                }
                let saved = phone.update_schedule(&id, &request).await;
                (Some(id), saved.map(Changed::Saved))
            },
            SchedulesAction::Delete(id) => {
                if !self.begin(Some(id.clone())) {
                    return;
                }
                let gone = phone.delete_schedule(&id).await;
                (Some(id.clone()), gone.map(|()| Changed::Deleted(id)))
            },
            SchedulesAction::Pause(id) => {
                if !self.begin(Some(id.clone())) {
                    return;
                }
                (
                    Some(id.clone()),
                    phone.pause_schedule(&id).await.map(Changed::Saved),
                )
            },
            SchedulesAction::Resume(id) => {
                if !self.begin(Some(id.clone())) {
                    return;
                }
                (
                    Some(id.clone()),
                    phone.resume_schedule(&id).await.map(Changed::Saved),
                )
            },
            SchedulesAction::RunNow(id) => {
                if !self.begin(Some(id.clone())) {
                    return;
                }
                let fired = phone.run_schedule_now(&id).await;
                (Some(id.clone()), fired.map(|run| Changed::Fired(id, run)))
            },
        };
        self.settle(target, change).await;
    }

    async fn settle(&self, target: Option<ScheduledJobId>, change: Result<Changed, PhoneError>) {
        let outcome = match change {
            Ok(Changed::Saved(summary)) => ScheduleChange::Saved(summary.id),
            Ok(Changed::Deleted(schedule)) => ScheduleChange::Deleted(schedule),
            Ok(Changed::Fired(schedule, run)) => ScheduleChange::Fired { schedule, run },
            Err(error) => ScheduleChange::Refused {
                schedule: target.clone(),
                fault: self.context.fault(&error),
            },
        };
        let closes = matches!(
            outcome,
            ScheduleChange::Saved(_) | ScheduleChange::Deleted(_)
        );
        self.cell.update(|state| {
            state.changing.retain(|held| *held != target);
            if closes && state.opened.as_ref().map(|open| &open.summary.id) == target.as_ref() {
                state.opened = None;
            }
            state.last_change = Some(outcome);
        });
        self.refresh().await;
    }

    async fn open(&self, id: ScheduledJobId) {
        if !self.begin(Some(id.clone())) {
            return;
        }
        let read = self.context.phone().read_schedule(&id).await;
        let read = read.map_err(|error| self.context.fault(&error));
        let target = Some(id);
        self.cell.update(|state| {
            state.changing.retain(|held| *held != target);
            match read {
                Ok(detail) => state.opened = Some(detail),
                Err(fault) => {
                    state.last_change = Some(ScheduleChange::Refused {
                        schedule: target,
                        fault,
                    });
                },
            }
        });
    }

    fn begin(&self, target: Option<ScheduledJobId>) -> bool {
        let mut fresh = false;
        self.cell.update(|state| {
            if !state.changing.contains(&target) {
                state.changing.push(target);
                fresh = true;
            }
        });
        fresh
    }

    async fn refresh(&self) {
        match self.context.phone().list_schedules().await {
            Ok(page) => {
                let now = self.context.now();
                self.cell.update(|state| {
                    state.schedules = page.schedules;
                    state.refreshed_at = Some(now);
                    state.phase = Phase::loaded(!state.schedules.is_empty());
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

enum Changed {
    Saved(ScheduleSummary),
    Deleted(ScheduledJobId),
    Fired(ScheduledJobId, StartRemoteSessionResponse),
}
