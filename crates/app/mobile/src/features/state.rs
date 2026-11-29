//! [`FeaturePhase`] and [`FeatureFault`]: the phase every feature machine
//! reports and why one of its calls failed, as binding types.
//!
//! A fault keeps the status and the instance's `error_key`, never a
//! response body, header or credential.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::SystemTime;

use systemprompt_client::{CertificateRefusal, ProtocolFailure, TransportFailure};
use systemprompt_harness::client::core::{Fault, Phase};

use crate::error::Limit;

#[uniffi::remote(Enum)]
pub enum TransportFailure {
    Connect,
    Timeout,
    Body,
    Request,
    StreamExhausted,
    Certificate { refusal: CertificateRefusal },
}

#[uniffi::remote(Enum)]
pub enum CertificateRefusal {
    Untrusted,
    HostnameMismatch,
    Expired,
    Other,
}

/// Why a feature machine's call failed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FeatureFault {
    CredentialRefused,
    Forbidden { error_key: Option<String> },
    PolicyDenied,
    NotFound { error_key: Option<String> },
    Limit { limit: Limit },
    BelowMinimumVersion,
    Network { failure: TransportFailure },
    Protocol { status: Option<u16> },
}

/// Where a feature machine, or one part of it, is: `Stale` holds data from
/// the refresh at `since` after a later one failed with `fault`, `Waiting` an
/// action of the user in flight, `Error` nothing to show.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FeaturePhase {
    Loading,
    Empty,
    Content,
    Stale {
        since: SystemTime,
        fault: FeatureFault,
    },
    Waiting,
    Error {
        fault: FeatureFault,
    },
}

pub(crate) fn fault(fault: &Fault) -> FeatureFault {
    match fault {
        Fault::CredentialRefused => FeatureFault::CredentialRefused,
        Fault::Forbidden { error_key } => FeatureFault::Forbidden {
            error_key: error_key.clone(),
        },
        Fault::PolicyDenied => FeatureFault::PolicyDenied,
        Fault::NotFound { error_key } => FeatureFault::NotFound {
            error_key: error_key.clone(),
        },
        Fault::Limit(limit) => FeatureFault::Limit {
            limit: Limit::from(limit.clone()),
        },
        Fault::BelowMinimumVersion => FeatureFault::BelowMinimumVersion,
        Fault::Network(failure) => FeatureFault::Network { failure: *failure },
        Fault::Protocol(failure) => FeatureFault::Protocol {
            status: status_of(failure),
        },
    }
}

pub(crate) fn phase(phase: &Phase) -> FeaturePhase {
    match phase {
        Phase::Loading => FeaturePhase::Loading,
        Phase::Empty => FeaturePhase::Empty,
        Phase::Content => FeaturePhase::Content,
        Phase::Stale {
            since,
            fault: failure,
        } => FeaturePhase::Stale {
            since: SystemTime::from(*since),
            fault: fault(failure),
        },
        Phase::Waiting => FeaturePhase::Waiting,
        Phase::Error(failure) => FeaturePhase::Error {
            fault: fault(failure),
        },
    }
}


pub(crate) const fn status_of(failure: &ProtocolFailure) -> Option<u16> {
    match failure {
        ProtocolFailure::UnexpectedStatus(refusal) => Some(refusal.status),
        _ => None,
    }
}
