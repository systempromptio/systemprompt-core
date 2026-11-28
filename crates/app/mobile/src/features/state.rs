//! [`FeaturePhase`] and [`FeatureFault`]: the phase every feature machine
//! reports and why one of its calls failed, as binding types.
//!
//! A fault keeps the status and the instance's `error_key`, never a
//! response body, header or credential.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::SystemTime;

use systemprompt_client::TransportFailure;

use crate::error::Limit;

#[uniffi::remote(Enum)]
pub enum TransportFailure {
    Connect,
    Timeout,
    Body,
    Request,
    StreamExhausted,
}

/// Why a feature machine's call failed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FeatureFault {
    CredentialRefused,
    Forbidden { error_key: Option<String> },
    NotFound { error_key: Option<String> },
    Limit { limit: Limit },
    BelowMinimumVersion,
    Network { failure: TransportFailure },
    Protocol { status: Option<u16> },
}

/// Where a feature machine, or one part of it, is: `Stale` holds data from
/// the refresh at `since` after a later one failed, `Waiting` an action of
/// the user in flight, `Error` nothing to show.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FeaturePhase {
    Loading,
    Empty,
    Content,
    Stale { since: SystemTime },
    Waiting,
    Error { fault: FeatureFault },
}
