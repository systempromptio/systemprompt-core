//! How a refused brain call reads on the brain screen.
//!
//! The mapping follows the desktop client's: a `404` with the
//! `brain_disabled` key, or with none (the routes are not mounted), is a
//! brain the instance has not enabled; `409` `fact_tombstoned` is an erased
//! fact; any other `409` a conflict; `400` and `422` a refused input; a
//! `5xx` and a transport failure an instance that cannot be reached.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_client::{LimitRefusal, PhoneError, ProtocolFailure, Refusal};

use crate::client::screen::brain::BrainFailure;

const DISABLED_KEY: &str = "brain_disabled";
const TOMBSTONED_KEY: &str = "fact_tombstoned";
const RATE_LIMITED: u16 = 429;

#[must_use]
pub fn failure_of(error: &PhoneError) -> BrainFailure {
    match error {
        PhoneError::Unauthorised => BrainFailure::SignedOut,
        PhoneError::Forbidden(_) | PhoneError::PolicyDenied => BrainFailure::Forbidden,
        PhoneError::NotFound(refusal) => match refusal.error_key.as_deref() {
            None | Some(DISABLED_KEY) => BrainFailure::Disabled,
            Some(_) => BrainFailure::NotFound,
        },
        PhoneError::LimitRefused(LimitRefusal::Instance(refusal))
            if refusal.status == RATE_LIMITED =>
        {
            BrainFailure::RateLimited
        },
        PhoneError::LimitRefused(_) => BrainFailure::Invalid,
        PhoneError::Transport { .. } => BrainFailure::Unreachable,
        PhoneError::Protocol(ProtocolFailure::UnexpectedStatus(refusal)) => of_status(refusal),
        PhoneError::BelowMinimumVersion | PhoneError::Protocol(_) => BrainFailure::Unexpected,
    }
}

fn of_status(refusal: &Refusal) -> BrainFailure {
    match refusal.status {
        409 if refusal.error_key.as_deref() == Some(TOMBSTONED_KEY) => BrainFailure::Tombstoned,
        409 => BrainFailure::Conflict,
        400 | 422 => BrainFailure::Invalid,
        500.. => BrainFailure::Unreachable,
        _ => BrainFailure::Unexpected,
    }
}
