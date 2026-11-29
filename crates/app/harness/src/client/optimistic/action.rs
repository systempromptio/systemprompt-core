//! [`Action`]: one mutating action's state machine.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::client::core::Fault;
use crate::client::optimistic::kind::{ActionKind, Policy};

/// Whether the action's local effect is on screen while it is in flight.
/// Only an `Optimistic` action reaches `Applied`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalEffect {
    Applied,
    Withheld,
}

/// Why an action was rolled back: the server refused it, or it was queued
/// behind a refused action on the same target and depended on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RollbackReason {
    Refused(Fault),
    PriorRefused,
}

/// Where an action stands. `RolledBack` is pending again (a retry submits
/// it anew) with the reason the last attempt failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionPhase {
    Idle,
    InFlight { effect: LocalEffect },
    Confirmed,
    RolledBack { reason: RollbackReason },
}

/// What befalls an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionEvent {
    Submitted,
    ServerConfirmed,
    ServerRefused(Fault),
}

/// What a binding does in answer to an event. `ApplyLocal` and
/// `RevertLocal` come only from an `Optimistic` action, `ShowResolved` and
/// `ReturnToPending` only from a `ConfirmFirst` one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionEffect {
    ApplyLocal,
    ShowInFlight,
    Send,
    ShowResolved,
    RevertLocal { reason: RollbackReason },
    ReturnToPending { reason: RollbackReason },
}

/// One mutating action. Its phase is private and moves only through
/// [`Action::step`], so the policy's rule holds by construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    kind: ActionKind,
    phase: ActionPhase,
}

impl Action {
    #[must_use]
    pub const fn new(kind: ActionKind) -> Self {
        Self {
            kind,
            phase: ActionPhase::Idle,
        }
    }

    #[must_use]
    pub const fn kind(&self) -> ActionKind {
        self.kind
    }

    #[must_use]
    pub const fn policy(&self) -> Policy {
        self.kind.policy()
    }

    #[must_use]
    pub const fn phase(&self) -> &ActionPhase {
        &self.phase
    }

    #[must_use]
    pub const fn is_in_flight(&self) -> bool {
        matches!(self.phase, ActionPhase::InFlight { .. })
    }

    #[must_use]
    pub const fn shows_resolved(&self) -> bool {
        matches!(
            self.phase,
            ActionPhase::Confirmed
                | ActionPhase::InFlight {
                    effect: LocalEffect::Applied
                }
        )
    }

    pub fn step(&mut self, event: ActionEvent) -> Vec<ActionEffect> {
        match event {
            ActionEvent::Submitted => self.submit(true),
            ActionEvent::ServerConfirmed => self.confirm(),
            ActionEvent::ServerRefused(fault) => self.roll_back(RollbackReason::Refused(fault)),
        }
    }

    pub(super) fn submit(&mut self, send: bool) -> Vec<ActionEffect> {
        if matches!(
            self.phase,
            ActionPhase::InFlight { .. } | ActionPhase::Confirmed
        ) {
            return Vec::new();
        }
        let (effect, shown) = match self.policy() {
            Policy::Optimistic => (LocalEffect::Applied, ActionEffect::ApplyLocal),
            Policy::ConfirmFirst => (LocalEffect::Withheld, ActionEffect::ShowInFlight),
        };
        self.phase = ActionPhase::InFlight { effect };
        let mut effects = vec![shown];
        if send {
            effects.push(ActionEffect::Send);
        }
        effects
    }

    fn confirm(&mut self) -> Vec<ActionEffect> {
        let ActionPhase::InFlight { effect } = self.phase else {
            return Vec::new();
        };
        self.phase = ActionPhase::Confirmed;
        match effect {
            LocalEffect::Applied => Vec::new(),
            LocalEffect::Withheld => vec![ActionEffect::ShowResolved],
        }
    }

    pub(super) fn roll_back(&mut self, reason: RollbackReason) -> Vec<ActionEffect> {
        let ActionPhase::InFlight { effect } = self.phase else {
            return Vec::new();
        };
        self.phase = ActionPhase::RolledBack {
            reason: reason.clone(),
        };
        vec![match effect {
            LocalEffect::Applied => ActionEffect::RevertLocal { reason },
            LocalEffect::Withheld => ActionEffect::ReturnToPending { reason },
        }]
    }
}
