//! The approvals, runs and schedules facts.

use systemprompt_mobile::{ApprovalsSnapshot, RunStart, ScheduleOutcome};
use systemprompt_models::sessions::{ExecutionMode, ScheduleState};

use super::drive::Drive;
use super::facts::{Fact, holds, in_order, same};

impl Drive {
    pub(super) fn check_runs(&self, fact: &Fact) -> Result<(), String> {
        match fact {
            Fact::Pending { count } => same(&self.approvals_state()?.pending.len(), count),
            Fact::Decided {
                call_id,
                recording,
                outcome,
            } => {
                let state = self.approvals_state()?;
                let decided = state
                    .decided
                    .iter()
                    .find(|d| &d.call_id == call_id)
                    .ok_or("not decided")?;
                same(&decided.recording, &recording.recording())?;
                same(&decided.outcome, outcome)
            },
            Fact::InstanceDecisions { call_id, decisions } => {
                let got: Vec<_> = self
                    .instance
                    .decisions()
                    .into_iter()
                    .filter(|d| &d.call_id == call_id)
                    .map(|d| d.decision)
                    .collect();
                same(&got, decisions)
            },
            Fact::RunStarted => {
                let state = self.runs.as_ref().ok_or("no run list")?.state();
                holds(
                    matches!(state.started, Some(RunStart::Started { .. })) && !state.starting,
                    || format!("{state:?}"),
                )
            },
            Fact::RunsListed { context_ids } => {
                let state = self.runs.as_ref().ok_or("no run list")?.state();
                let got: Vec<_> = state
                    .runs
                    .iter()
                    .map(|run| run.context_id.clone())
                    .collect();
                same(&got, context_ids)
            },
            Fact::RunFollowed { events, outputs } => {
                let state = self.run_detail()?.state();
                in_order(state.events.iter().map(|e| e.seq), *events)?;
                same(&state.outputs.len(), outputs)
            },
            Fact::RunState { state } => {
                let summary = self
                    .run_detail()?
                    .state()
                    .summary
                    .ok_or("the run has no summary")?;
                same(&summary.state, state)
            },
            Fact::Controls { commands } => {
                let got: Vec<_> = self
                    .instance
                    .controls()
                    .into_iter()
                    .map(|c| c.command)
                    .collect();
                same(&got, commands)
            },
            Fact::Schedule { paused } => {
                let state = self.schedules.as_ref().ok_or("no schedules")?.state();
                let first = state.schedules.first().ok_or("no schedule is listed")?;
                same(&matches!(first.state, ScheduleState::Paused { .. }), paused)
            },
            Fact::ScheduleFired => {
                let state = self.schedules.as_ref().ok_or("no schedules")?.state();
                let Some(ScheduleOutcome::Fired { run, .. }) = state.last_change else {
                    return Err(format!("the last change is {:?}", state.last_change));
                };
                same(&run.mode, &ExecutionMode::Remote)?;
                let listed = self.runs.as_ref().ok_or("no run list")?.state();
                holds(
                    listed.runs.iter().any(|r| r.context_id == run.context_id),
                    || "the fired run is not listed".to_owned(),
                )
            },
            _ => self.check_talk(fact),
        }
    }

    fn approvals_state(&self) -> Result<ApprovalsSnapshot, String> {
        Ok(self
            .approvals
            .as_ref()
            .ok_or("approvals were never opened")?
            .state())
    }
}
