//! The domain phase every client machine reports, as a view reads it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};

/// The domain phase of a machine or of one of its parts.
///
/// `Content` and `Stale` both mean the state holds data; `Stale` says the
/// data is known to be old: since when it was last current, and the fault
/// the last refresh failed with, so a screen can tell an unreachable
/// instance from a failing one. `Waiting` means an action the user took is in
/// flight.
///
/// `map_fault` gives the same phase with its fault turned into another type,
/// so a surface can read a machine's phase through a plain fault of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase<E> {
    Loading,
    Empty,
    Content,
    Stale { since: DateTime<Utc>, fault: E },
    Waiting,
    Error(E),
}

impl<E> Phase<E> {
    #[must_use]
    pub const fn loaded(has_content: bool) -> Self {
        if has_content {
            Self::Content
        } else {
            Self::Empty
        }
    }

    #[must_use]
    pub const fn failed(error: E, last_current: Option<DateTime<Utc>>) -> Self {
        match last_current {
            Some(since) => Self::Stale {
                since,
                fault: error,
            },
            None => Self::Error(error),
        }
    }

    #[must_use]
    pub fn map_fault<F>(self, into: impl FnOnce(E) -> F) -> Phase<F> {
        match self {
            Self::Loading => Phase::Loading,
            Self::Empty => Phase::Empty,
            Self::Content => Phase::Content,
            Self::Stale { since, fault } => Phase::Stale {
                since,
                fault: into(fault),
            },
            Self::Waiting => Phase::Waiting,
            Self::Error(fault) => Phase::Error(into(fault)),
        }
    }
}
