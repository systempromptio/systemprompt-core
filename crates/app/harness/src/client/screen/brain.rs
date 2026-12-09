//! The brain screens' models, `systemprompt_screens::brain`, and the
//! reduction of a client error to what the person can act on.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::client::ClientError;
pub use systemprompt_screens::brain::{
    ActionOutcome, Availability, BrainFailure, Decision, DecisionOutcome, FactAction, FactDetail,
    FactFilter, FactListing, FilterError, LatestReplies, Load, PAGE_SIZE, ProposalInbox,
};

#[must_use]
pub const fn failure_of_client(error: &ClientError) -> BrainFailure {
    match error {
        ClientError::Unauthorized { .. }
        | ClientError::SessionMismatch { .. }
        | ClientError::Credential(_) => BrainFailure::SignedOut,
        ClientError::RouteRefused { .. } | ClientError::Forbidden { .. } => BrainFailure::Forbidden,
        ClientError::RateLimited { .. } => BrainFailure::RateLimited,
        ClientError::Unreachable { .. } => BrainFailure::Unreachable,
        _ => BrainFailure::Unexpected,
    }
}
