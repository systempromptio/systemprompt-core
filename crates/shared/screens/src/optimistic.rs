//! The mutating actions a surface offers, each one's policy, and the offline
//! queue as a view reads it.
//!
//! The machines that move them (`Action`,
//! `Outbox`) stay in `systemprompt_harness::client::optimistic`, which
//! re-exports these at their old paths.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::TimeDelta;

/// How an action is shown before the server answers.
///
/// `Optimistic` actions have an undo path, so their local effect is shown at
/// once; `ConfirmFirst` actions are decisions the server can refuse and that
/// cannot be undone, so they are shown in flight until confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Policy {
    Optimistic,
    ConfirmFirst,
}

/// A mutating action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionKind {
    Approve,
    Deny,
    Widen,
    Steer,
    Cancel,
    Send,
    MarkRead,
    ModeSwitch,
}

impl ActionKind {
    pub const ALL: [Self; 8] = [
        Self::Approve,
        Self::Deny,
        Self::Widen,
        Self::Steer,
        Self::Cancel,
        Self::Send,
        Self::MarkRead,
        Self::ModeSwitch,
    ];

    #[must_use]
    pub const fn policy(self) -> Policy {
        match self {
            Self::Approve | Self::Deny | Self::Widen => Policy::ConfirmFirst,
            Self::Steer | Self::Cancel | Self::Send | Self::MarkRead | Self::ModeSwitch => {
                Policy::Optimistic
            },
        }
    }
}

/// An action's id, issued by the outbox in submission order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionId(pub u64);

/// What an action acts on (a session, an approval): the unit of order
/// dependence in the queue.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Target(pub String);

/// One action waiting in the offline queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedItem {
    pub id: ActionId,
    pub kind: ActionKind,
    pub target: Target,
    pub age: TimeDelta,
}

/// The offline queue as data: the actions not yet sent, oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueView {
    pub count: usize,
    pub items: Vec<QueuedItem>,
}
