//! The pump of one running `Remote` session: the role's lines into the
//! session record, and the session's control into the role.
//!
//! Every AG-UI event the role writes is appended after the last recorded one,
//! except an event only the instance writes (a reserved custom name or a
//! snapshot), which is dropped. A role line is at most `MAX_LINE` bytes and its
//! whole output at most `MAX_OUTPUT`; past either the session fails. A held
//! call becomes a pending governance approval for the session's owner (a call
//! naming a managed MCP target [`HeldTargets`] does not admit is rejected to
//! the role and never held), opened under an id no other call holds (a call
//! id already in the store is refused, never taken over), linked to this
//! session and announced by an
//! `approval_requested` event with the owner's notification, all in one
//! transaction. A tool the owner allowed for the session is answered from the
//! live grant, re-checked against governance, as the owner's own decision,
//! when the start carried a decider ([`SessionGrants`]); a grant the decision
//! refuses leaves the call waiting for the owner, and so does every grant of
//! a session started without one. The
//! decision the approval store records comes back as `Decided` and is answered
//! to the role's engine. Steering and cancel pass straight through; a steer's
//! text is recorded first as the owner's message in the current turn, since
//! the role records only what the assistant says, and kept until the role
//! says it took it. Every event is recorded under the pump's turn: the first
//! prompt's turn, or the next one for a re-launched role.
//!
//! The role's `turn_ended` line, read while it holds no call, ends the turn:
//! a `RUN_FINISHED` event closes it in the log, and what the turn becomes is
//! decided under the record's lock (`release`): released, or for a session a
//! schedule started completed, when nothing waits; cancelled when a cancel
//! reached the pump; and otherwise re-launched at once by this same pump,
//! which keeps its node slot, its directory lock and its control channel, for
//! the steers the role never took and those that arrived since. The role's
//! `finished` line, the end of its output, the wall clock and shutdown each end
//! the pump; the wall clock stands still while the role waits on its owner
//! (a question unanswered or a call held, [`RoleClock`]); a role whose credentials were not revoked keeps its data root for
//! the start-up sweep. A command that cannot be written to a role that has
//! already exited is kept in the pump's account, not treated as a failure. A
//! role that failed, refused its sandbox or ran out of time leaves a
//! `RUN_ERROR` naming how, so the session's log says why it stopped; a
//! failed session a schedule started also tells the schedule's owner, as a
//! failed fire does.
//!
//! What the role writes is bounded: every `WRITTEN_POLL` the pump measures the
//! workspace and the data root together, and past the session's `written_bytes`
//! (or when they cannot be measured) it ends the session itself: the role's
//! process tree is killed at once (`RoleEnd::Kill`), a `RUN_ERROR` event naming
//! the bound is appended, and the session is recorded `Failed`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::time::Duration;

use systemprompt_governance::policy::ApprovalRepository;
use systemprompt_identifiers::{AgentName, ContextId, InstanceId, ModelId, ScheduledJobId, UserId};
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::ai::EffortLevel;
use systemprompt_models::sessions::{
    DeviceControl, RemoteRoleControl, RemoteRoleOutcome, SessionState, TurnIndex, WorkspaceSource,
};
use tokio::sync::OwnedSemaphorePermit;
use tokio_util::sync::CancellationToken;

mod children;
mod control;
mod ending;
mod lines;
mod release;
mod streams;
mod turns;
use control::send;
pub(crate) use ending::run_error;
use ending::{Ending, Forwarded, Stop, past_written_bound};
use streams::Streams;
pub(crate) use turns::{
    FIRST_TURN, OwnerMessage, Waiting, owner_events, prompt_events, record_unrun,
};

use super::clock::RoleClock;
use super::error::RemoteRunError;
use super::grants::SessionGrants;
use super::handler::RemoteRunHandler;
use super::launcher::{RoleGuard, RoleProcess};
use super::owner::SessionOwner;
use super::runtime::{ControlReceiver, RemoteSessions};
use super::targets::HeldTargets;
use super::workspace::{SessionDirs, leave_changes, retain_for_sweep};
use crate::approvals::ApprovalService;
use crate::sessions::SessionService;

const WRITTEN_POLL: Duration = Duration::from_secs(1);

enum Next {
    Shutdown,
    Deadline,
    Measure,
    Control(Option<DeviceControl>),
    Line(std::io::Result<Option<String>>),
}

pub(crate) struct Pump {
    pub(crate) context_id: ContextId,
    pub(crate) owner: UserId,
    pub(crate) agent: AgentName,
    pub(crate) model: Option<ModelId>,
    pub(crate) effort: Option<EffortLevel>,
    pub(crate) sessions: SessionService,
    pub(crate) approvals: ApprovalService,
    pub(crate) grants: SessionGrants,
    pub(crate) store: ApprovalRepository,
    pub(crate) running: RemoteSessions,
    pub(crate) control: ControlReceiver,
    pub(crate) targets: HeldTargets,
    pub(crate) wall_clock: Duration,
    pub(crate) approval_timeout: Duration,
    pub(crate) written_bytes: u64,
    pub(crate) dirs: SessionDirs,
    pub(crate) workspace: WorkspaceSource,
    pub(crate) slot: OwnedSemaphorePermit,
    pub(crate) held: SessionOwner,
    pub(crate) node_id: InstanceId,
    pub(crate) turn: TurnIndex,
    pub(crate) forwarded: Forwarded,
    pub(crate) cancelled: bool,
    pub(crate) release_on_turn_end: bool,
    pub(crate) schedule: Option<ScheduledJobId>,
    pub(crate) relauncher: RemoteRunHandler,
}

impl Pump {
    pub(crate) async fn run(mut self, mut process: RoleProcess, cancel: CancellationToken) {
        loop {
            let RoleProcess {
                output,
                input,
                guard,
            } = process;
            let mut streams = Streams {
                output,
                partial: Vec::new(),
                read: 0,
                input,
                held: HashMap::new(),
                clock: RoleClock::start(self.wall_clock, tokio::time::Instant::now()),
            };
            let stop = match self.drive(&mut streams, &cancel).await {
                Ok(stop) => stop,
                Err(error) => {
                    tracing::warn!(context_id = %self.context_id, %error, "remote session pump failed");
                    Stop::End(Ending::Role(RemoteRoleOutcome::Failed))
                },
            };
            let next = match stop {
                Stop::End(outcome) => return self.finish(outcome, streams, guard).await,
                Stop::TurnEnded {
                    session,
                    unabsorbed,
                } => {
                    drop(streams);
                    self.turn_over(&session, unabsorbed, guard).await
                },
            };
            let Some(next) = next else {
                return self.leave();
            };
            process = next;
        }
    }

    async fn tell_schedule(&self, reason: &str) {
        if let (Some(schedule), Some(notices)) =
            (&self.schedule, &self.relauncher.parts.schedule_notices)
        {
            notices.session_failed(schedule, &self.owner, reason).await;
        }
    }

    async fn tell_schedule_finished(&self) {
        if let (Some(schedule), Some(notices)) =
            (&self.schedule, &self.relauncher.parts.schedule_notices)
        {
            notices.session_finished(schedule, &self.owner).await;
        }
    }

    fn leave(self) {
        let Self { held, slot, .. } = self;
        drop(held);
        drop(slot);
    }

    async fn finish(mut self, outcome: Ending, streams: Streams, guard: Box<dyn RoleGuard>) {
        let unrun = self.take_unrun(Vec::new());
        drop(streams);
        let revoked = guard.finish(outcome.role_end()).await;
        leave_changes(&self.dirs, &self.workspace, revoked.is_ok()).await;
        let why = outcome.record(self.written_bytes);
        let reason = match &why {
            Some(AgUiEvent::RunError { payload, .. }) => payload.message.clone(),
            _ => "the session ended without finishing".to_owned(),
        };
        if let Some(event) = why
            && let Err(error) = self
                .sessions
                .append_next(&self.context_id, self.turn, vec![event])
                .await
        {
            tracing::warn!(context_id = %self.context_id, %error, "why the pump ended a remote session was not recorded");
        }
        record_unrun(&self.sessions, &self.context_id, &unrun, None).await;
        let recorded = self
            .sessions
            .update_state(&self.context_id, outcome.state())
            .await;
        if let Err(error) = &recorded {
            tracing::warn!(context_id = %self.context_id, %error, "remote session end not recorded");
        }
        retain_for_sweep(&self.dirs, revoked, recorded.is_ok()).await;
        if outcome.state() == SessionState::Failed {
            self.tell_schedule(&reason).await;
        } else if outcome.state() == SessionState::Completed && recorded.is_ok() {
            self.tell_schedule_finished().await;
        }
        drop(self.held);
        tracing::info!(context_id = %self.context_id, ?outcome, "remote session ended");
        drop(self.slot);
    }

    async fn drive(
        &mut self,
        streams: &mut Streams,
        cancel: &CancellationToken,
    ) -> Result<Stop, RemoteRunError> {
        let mut measure = tokio::time::interval(WRITTEN_POLL);
        measure.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let deadline = streams.clock.deadline();
            let next = tokio::select! {
                () = cancel.cancelled() => Next::Shutdown,
                () = until(deadline) => Next::Deadline,
                _ = measure.tick() => Next::Measure,
                command = self.control.recv() => Next::Control(command),
                line = streams.next_line() => Next::Line(line),
            };
            match next {
                Next::Shutdown => {
                    send(streams.input.as_mut(), &RemoteRoleControl::Abort {}).await?;
                    return Ok(Stop::End(Ending::Role(RemoteRoleOutcome::Aborted)));
                },
                Next::Deadline => {
                    send(streams.input.as_mut(), &RemoteRoleControl::Abort {}).await?;
                    return Ok(Stop::End(Ending::Role(RemoteRoleOutcome::TimedOut)));
                },
                Next::Measure => {
                    if let Some(ending) =
                        past_written_bound(&self.context_id, &self.dirs, self.written_bytes).await
                    {
                        return Ok(Stop::End(ending));
                    }
                },
                Next::Control(None) => {},
                Next::Control(Some(command)) => self.apply(streams, command).await?,
                Next::Line(line) => match line? {
                    None => return Ok(Stop::End(Ending::Role(RemoteRoleOutcome::Failed))),
                    Some(text) => {
                        if let Some(stop) = self.take(streams, &text).await? {
                            return Ok(stop);
                        }
                    },
                },
            }
            let held = streams.held.len();
            streams.clock.set_held(held, tokio::time::Instant::now());
        }
    }
}

async fn until(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending::<()>().await,
    }
}
