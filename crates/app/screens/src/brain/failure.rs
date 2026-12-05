//! How a failed brain call is shown: the error reduced to what the person can
//! act on.
//!
//! The error itself is logged where it happens, and the members
//! layer of `systemprompt-harness`, which owns the brain's error type,
//! reduces it to this.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// What went wrong with a brain call, as a view tells the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrainFailure {
    NoInstance,
    Unconfirmed,
    Disabled,
    NotFound,
    Forbidden,
    Tombstoned,
    Conflict,
    Invalid,
    SignedOut,
    RateLimited,
    Unreachable,
    Unexpected,
}

impl BrainFailure {
    #[must_use]
    pub const fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::Unconfirmed | Self::RateLimited | Self::Unreachable | Self::Unexpected
        )
    }
}
