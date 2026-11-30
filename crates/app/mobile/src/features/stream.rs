//! A followed session stream as the chat and runs surfaces report it: its
//! phase and its served events.
//!
//! An event crosses with its position, its AG-UI type and instant, and its
//! body as the instance served it: the redacted AG-UI JSON of the client
//! projection, which carries no raw tool-call argument.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::SystemTime;

use systemprompt_harness::client::core::{ObservedEvent, StreamEnd, StreamPhase as Followed};
use systemprompt_models::agui::{AgUiEvent, AgUiEventType};

use crate::features::state::{FeatureFault, fault};

#[uniffi::remote(Enum)]
pub enum AgUiEventType {
    RunStarted,
    RunFinished,
    RunError,
    StepStarted,
    StepFinished,
    TextMessageStart,
    TextMessageContent,
    TextMessageEnd,
    ToolCallStart,
    ToolCallArgs,
    ToolCallEnd,
    ToolCallResult,
    StateSnapshot,
    StateDelta,
    MessagesSnapshot,
    Custom,
}

/// Where a followed stream is.
///
/// Closed in the background (`Paused`) and resumed from its last event in
/// the foreground. `Reconnecting` says the connection dropped and is being
/// resumed after the last event received; `attempt` counts the tries since
/// that event, and the next event reports `Live`. A stream opened while the
/// app is in the background (before the first `App::foreground`) reports
/// `Paused` until the app comes to the foreground.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum StreamPhase {
    Idle,
    Connecting,
    Reconnecting { attempt: u32 },
    Live,
    Paused,
    Finished,
    Failed { fault: FeatureFault },
}

/// One served session event at its position in the session's log.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SessionEvent {
    pub seq: u64,
    pub turn: u32,
    pub kind: AgUiEventType,
    pub at: SystemTime,
    pub body: String,
}

impl SessionEvent {
    /// The served event read back into its AG-UI shape, so a host folds a
    /// session's events without parsing the body itself; `None` for a body
    /// this build cannot read.
    #[must_use]
    pub fn agui(&self) -> Option<AgUiEvent> {
        serde_json::from_str(&self.body).ok()
    }
}

pub(crate) fn stream_phase(followed: &Followed) -> StreamPhase {
    match followed {
        Followed::Idle => StreamPhase::Idle,
        Followed::Connecting => StreamPhase::Connecting,
        Followed::Reconnecting { attempt } => StreamPhase::Reconnecting { attempt: *attempt },
        Followed::Live => StreamPhase::Live,
        Followed::Paused => StreamPhase::Paused,
        Followed::Ended(StreamEnd::Finished) => StreamPhase::Finished,
        Followed::Ended(StreamEnd::Failed(failure)) => StreamPhase::Failed {
            fault: fault(failure),
        },
    }
}

pub(crate) fn events(observed: &[ObservedEvent]) -> Vec<SessionEvent> {
    observed.iter().filter_map(event).collect()
}

fn event(observed: &ObservedEvent) -> Option<SessionEvent> {
    let agui = observed.agui();
    let body = serde_json::to_string(&observed.event)
        .inspect_err(|error| tracing::warn!(%error, seq = observed.seq.0, "a served session event did not encode"))
        .ok()?;
    Some(SessionEvent {
        seq: observed.seq.0,
        turn: observed.turn.0,
        kind: agui.event_type(),
        at: SystemTime::from(agui.timestamp()),
        body,
    })
}
