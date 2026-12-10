//! [`Run`]: one run's summary, its live events in order with no duplicate
//! and no gap, its outputs, and cancelling it.
//!
//! The run's stream is opened from its start and followed across every turn
//! of the session until the session is finished or released; a turn's
//! `RUN_FINISHED` is shown as an event and the stream reads on. In the
//! background it is closed and in the foreground it is resumed from the
//! last event shown. A cancel is sent once; its effect
//! is what the instance then reports for the run.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use parking_lot::Mutex;
use systemprompt_identifiers::{ContextId, MessageId, PhoneFeatureId};
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::sessions::{
    ClientControl, ExecutionMode, SessionCursor, SessionDetail, SessionSummary, TurnIndex,
};
use systemprompt_traits::OwnedTask;

use super::transcript::{Placement, Told, transcript_events};
use crate::client::core::{
    ClientContext, Fault, FollowUpdate, Follower, NotAdmitted, ObservedEvent, Phase, StateCell,
    StreamEnd, StreamPhase, features, follow,
};

#[derive(Debug, Clone, PartialEq)]
pub struct RunState {
    pub phase: Phase,
    pub context_id: ContextId,
    pub summary: Option<SessionSummary>,
    pub events: Vec<ObservedEvent>,
    pub cursor: Option<SessionCursor>,
    pub stream: StreamPhase,
    pub outputs: Vec<ObservedEvent>,
    pub cancelling: bool,
    pub control_fault: Option<Fault>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunAction {
    Refresh,
    Cancel,
    Steer(String),
}

/// One run. Dropping the last clone closes its stream.
#[derive(Debug, Clone)]
pub struct Run {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    cell: StateCell<RunState>,
    context: ClientContext,
    follower: Mutex<Option<Follower>>,
    reread: Arc<Mutex<Option<OwnedTask<()>>>>,
}

impl Run {
    pub async fn open(context: &ClientContext, context_id: ContextId) -> Result<Self, NotAdmitted> {
        context.require(&PhoneFeatureId::new(features::RUNS))?;
        let run = Self {
            inner: Arc::new(Inner {
                cell: StateCell::new(RunState {
                    phase: Phase::Loading,
                    context_id: context_id.clone(),
                    summary: None,
                    events: Vec::new(),
                    cursor: None,
                    stream: StreamPhase::Idle,
                    outputs: Vec::new(),
                    cancelling: false,
                    control_fault: None,
                }),
                context: context.clone(),
                follower: Mutex::new(None),
                reread: Arc::new(Mutex::new(None)),
            }),
        };
        run.refresh().await;
        let cell = run.inner.cell.clone();
        let reader = context.clone();
        let reread_slot = Arc::clone(&run.inner.reread);
        let follower = follow(context.clone(), context_id, None, move |update| {
            apply(&cell, &update);
            if matches!(update, FollowUpdate::Ended(StreamEnd::Finished)) {
                let cell = cell.clone();
                let reader = reader.clone();
                let task = OwnedTask::spawn("client-run-reread", async move {
                    reread(&reader, &cell).await;
                });
                drop(reread_slot.lock().replace(task));
            }
        });
        *run.inner.follower.lock() = Some(follower);
        Ok(run)
    }

    #[must_use]
    pub fn state(&self) -> RunState {
        self.inner.cell.get()
    }

    #[must_use]
    pub fn cell(&self) -> &StateCell<RunState> {
        &self.inner.cell
    }

    pub async fn act(&self, action: RunAction) {
        if self.inner.context.is_revoked() {
            return self
                .inner
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            RunAction::Refresh => self.refresh().await,
            RunAction::Cancel => self.control(ClientControl::Cancel).await,
            RunAction::Steer(text) => {
                self.control(ClientControl::Steer {
                    message_id: MessageId::generate(),
                    text,
                    context: Vec::new(),
                    activate: Vec::new(),
                    agent: None,
                    resume_agent: None,
                })
                .await;
            },
        }
    }

    async fn refresh(&self) {
        reread(&self.inner.context, &self.inner.cell).await;
    }

    async fn control(&self, command: ClientControl) {
        let cancel = command == ClientControl::Cancel;
        let mut send = false;
        self.inner.cell.update(|state| {
            if !(cancel && state.cancelling) {
                state.cancelling |= cancel;
                state.control_fault = None;
                send = true;
            }
        });
        if !send {
            return;
        }
        let context_id = self.state().context_id;
        let result = self
            .inner
            .context
            .phone()
            .control_session(&context_id, command)
            .await;
        if let Err(error) = result {
            let fault = self.inner.context.fault(&error);
            self.inner.cell.update(|state| {
                state.cancelling = false;
                state.control_fault = Some(fault);
            });
            return;
        }
        self.refresh().await;
        self.inner.cell.update(|state| state.cancelling = false);
    }
}

async fn reread(context: &ClientContext, cell: &StateCell<RunState>) {
    let context_id = cell.get().context_id;
    match context.phone().read_session(&context_id).await {
        Ok(detail) => cell.update(|state| {
            fill_transcript(state, &detail);
            state.summary = Some(detail.summary);
            state.phase = Phase::Content;
        }),
        Err(error) => {
            let fault = context.fault(&error);
            cell.update(|state| {
                state.phase = if state.summary.is_some() {
                    state.phase.clone()
                } else {
                    Phase::Error(fault)
                };
            });
        },
    }
}

fn fill_transcript(state: &mut RunState, detail: &SessionDetail) {
    if detail.summary.mode != ExecutionMode::Remote
        || state.stream != StreamPhase::Ended(StreamEnd::Finished)
    {
        return;
    }
    let finished = state
        .events
        .iter()
        .rposition(|event| matches!(event.agui(), AgUiEvent::RunFinished { .. }));
    let at = Placement {
        seq: detail.cursor.unwrap_or_default(),
        turn: finished.map_or_else(TurnIndex::default, |index| state.events[index].turn),
    };
    let transcript = transcript_events(&detail.messages, &Told::of(&state.events), at);
    if transcript.is_empty() {
        return;
    }
    let index = finished.unwrap_or(state.events.len());
    state.events.splice(index..index, transcript);
}

fn apply(cell: &StateCell<RunState>, update: &FollowUpdate) {
    cell.update(|state| {
        state.stream = StreamPhase::after(update);
        if let FollowUpdate::Event(event) = update {
            if state.cursor.is_some_and(|last| event.seq <= last) {
                return;
            }
            state.cursor = Some(event.seq);
            if matches!(event.agui(), AgUiEvent::ToolCallResult { .. }) {
                state.outputs.push(event.clone());
            }
            state.events.push(event.clone());
        }
    });
}
