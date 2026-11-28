//! [`ObservedEvent`]: one session event as a machine holds it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::sessions::{ClientEvent, ClientSessionEvent, SessionCursor, TurnIndex};

/// A served (redacted) session event at its position in the session's log.
///
/// Two observed events are equal when they sit at the same position with
/// the same serialized event: the contract's `ClientEvent` has no
/// `PartialEq` of its own.
#[derive(Debug, Clone)]
pub struct ObservedEvent {
    pub seq: SessionCursor,
    pub turn: TurnIndex,
    pub event: ClientEvent,
}

impl ObservedEvent {
    #[must_use]
    pub const fn agui(&self) -> &AgUiEvent {
        self.event.as_agui()
    }
}

impl From<ClientSessionEvent> for ObservedEvent {
    fn from(event: ClientSessionEvent) -> Self {
        Self {
            seq: event.seq,
            turn: event.turn,
            event: event.event,
        }
    }
}

impl PartialEq for ObservedEvent {
    fn eq(&self, other: &Self) -> bool {
        self.seq == other.seq
            && self.turn == other.turn
            && serde_json::to_value(&self.event).ok() == serde_json::to_value(&other.event).ok()
    }
}
