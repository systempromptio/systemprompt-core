//! [`Fault`]: why a machine's call failed, as a typed reason a screen can
//! state. It holds no credential, header or response body.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_client::{LimitRefusal, PhoneError, ProtocolFailure, TransportFailure};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    CredentialRefused,
    Forbidden { error_key: Option<String> },
    PolicyDenied,
    NotFound { error_key: Option<String> },
    Limit(LimitRefusal),
    BelowMinimumVersion,
    Network(TransportFailure),
    Protocol(ProtocolFailure),
}

impl From<&PhoneError> for Fault {
    fn from(error: &PhoneError) -> Self {
        match error {
            PhoneError::Unauthorised => Self::CredentialRefused,
            PhoneError::Forbidden(refusal) => Self::Forbidden {
                error_key: refusal.error_key.clone(),
            },
            PhoneError::PolicyDenied => Self::PolicyDenied,
            PhoneError::NotFound(refusal) => Self::NotFound {
                error_key: refusal.error_key.clone(),
            },
            PhoneError::LimitRefused(limit) => Self::Limit(limit.clone()),
            PhoneError::BelowMinimumVersion => Self::BelowMinimumVersion,
            PhoneError::Transport { kind, .. } => Self::Network(*kind),
            PhoneError::Protocol(failure) => Self::Protocol(failure.clone()),
        }
    }
}
