//! The mutating actions a surface offers and the one place each is mapped
//! to its policy.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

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
