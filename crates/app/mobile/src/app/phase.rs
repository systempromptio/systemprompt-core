//! The phase and the fault every exported machine snapshot reports, as the
//! harness client machines report them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::SystemTime;

use systemprompt_harness::client::core::{Fault, Phase};

use crate::error::Limit;

/// Why a machine's call failed, as a reason a screen can state. It carries
/// no credential, header or response body.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ClientFault {
    CredentialRefused,
    Forbidden { error_key: Option<String> },
    NotFound { error_key: Option<String> },
    Limit { limit: Limit },
    BelowMinimumVersion,
    Network,
    Protocol,
}

/// The domain phase of a machine: `Stale` holds data last current at
/// `since`; `Waiting` means an action the user took is in flight; `Error`
/// means there is nothing to show.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ClientPhase {
    Loading,
    Empty,
    Content,
    Stale { since: SystemTime },
    Waiting,
    Error { fault: ClientFault },
}

impl From<&Fault> for ClientFault {
    fn from(fault: &Fault) -> Self {
        match fault {
            Fault::CredentialRefused => Self::CredentialRefused,
            Fault::Forbidden { error_key } => Self::Forbidden {
                error_key: error_key.clone(),
            },
            Fault::NotFound { error_key } => Self::NotFound {
                error_key: error_key.clone(),
            },
            Fault::Limit(refusal) => Self::Limit {
                limit: Limit::from(refusal.clone()),
            },
            Fault::BelowMinimumVersion => Self::BelowMinimumVersion,
            Fault::Network(_) => Self::Network,
            Fault::Protocol(_) => Self::Protocol,
        }
    }
}

impl From<&Phase> for ClientPhase {
    fn from(phase: &Phase) -> Self {
        match phase {
            Phase::Loading => Self::Loading,
            Phase::Empty => Self::Empty,
            Phase::Content => Self::Content,
            Phase::Stale { since } => Self::Stale {
                since: SystemTime::from(*since),
            },
            Phase::Waiting => Self::Waiting,
            Phase::Error(fault) => Self::Error {
                fault: ClientFault::from(fault),
            },
        }
    }
}
