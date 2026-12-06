//! [`PhoneError`]: the one error every phone call returns.
//!
//! A refused credential, a refusal of access, a decision the instance's
//! policy refuses, a missing resource, a limit, a
//! version floor, a transport failure and a protocol failure each have their
//! own variant, so a caller matches on what happened rather than on a status
//! code. No variant holds a credential, a request header or a response body,
//! so neither `Display` nor `Debug` can print a secret.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use systemprompt_models::api::LimitCount;
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::sessions::APPROVAL_POLICY_DENIED;
use thiserror::Error;

use crate::tls::{CertificateRefusal, certificate_refusal};

pub type PhoneResult<T> = Result<T, PhoneError>;

#[derive(Debug, Error)]
pub enum PhoneError {
    #[error("the instance refused the credential")]
    Unauthorised,

    #[error("the instance forbids this call{}", Keyed(.0))]
    Forbidden(Refusal),

    #[error("the instance's policy does not let a person allow this held call")]
    PolicyDenied,

    #[error("the instance holds no such resource{}", Keyed(.0))]
    NotFound(Refusal),

    #[error("refused by a limit: {0}")]
    LimitRefused(LimitRefusal),

    #[error("this client is below the instance's minimum supported version")]
    BelowMinimumVersion,

    #[error("transport failure: {kind}")]
    Transport {
        kind: TransportFailure,
        #[source]
        source: Option<reqwest::Error>,
    },

    #[error("protocol failure: {0}")]
    Protocol(ProtocolFailure),
}

/// What the instance said when it refused: its status, `error_key` and, at
/// a counted limit, the count.
///
/// The free-text message is not kept, so nothing the server echoes back can
/// reach a log through this error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub error_key: Option<String>,
    pub at_limit: Option<LimitCount>,
}

struct Keyed<'a>(&'a Refusal);

impl fmt::Display for Keyed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0.error_key {
            Some(key) => write!(f, " ({}, {key})", self.0.status),
            None => write!(f, " ({})", self.0.status),
        }
    }
}

/// A limit that refused the call, either checked here before any request
/// was sent or reported by the instance.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LimitRefusal {
    #[error("the instance accepts no attachments")]
    AttachmentsDisabled,

    #[error("an attachment of {size} bytes and type {mime:?} is outside the instance's limits")]
    Attachment {
        mime: String,
        size: u64,
        limits: AttachmentLimits,
    },

    #[error("the instance refused the request as over a limit{}", Keyed(.0))]
    Instance(Refusal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TransportFailure {
    #[error("the connection could not be made")]
    Connect,
    #[error("the request timed out")]
    Timeout,
    #[error("the response body could not be read")]
    Body,
    #[error("the request could not be sent")]
    Request,
    #[error("the stream could not be resumed within its reconnect budget")]
    StreamExhausted,
    #[error("the instance's certificate was refused: {refusal}")]
    Certificate { refusal: CertificateRefusal },
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProtocolFailure {
    #[error("the instance answered an unexpected status{}", Keyed(.0))]
    UnexpectedStatus(Refusal),

    #[error("the response is not the contract type (line {line}, column {column})")]
    Undecodable { line: usize, column: usize },

    #[error("the stream skipped from cursor {after} to {got}")]
    StreamGap { after: u64, got: u64 },

    #[error("the stream event id {id:?} disagrees with its sequence number {seq}")]
    StreamIdMismatch { id: String, seq: u64 },

    #[error("the route {route} was called without a value for one of its segments")]
    MissingRouteParameter { route: &'static str },

    #[error("a query value does not encode as a single wire name")]
    Unencodable,

    #[error("the instance base URL cannot carry a route")]
    UnusableBaseUrl,
}

impl PhoneError {
    pub(crate) fn transport(error: reqwest::Error) -> Self {
        let kind = certificate_refusal(&error).map_or_else(
            || {
                if error.is_timeout() {
                    TransportFailure::Timeout
                } else if error.is_connect() {
                    TransportFailure::Connect
                } else if error.is_body() || error.is_decode() {
                    TransportFailure::Body
                } else {
                    TransportFailure::Request
                }
            },
            |refusal| TransportFailure::Certificate { refusal },
        );
        Self::Transport {
            kind,
            source: Some(error.without_url()),
        }
    }

    pub(crate) fn undecodable(error: &serde_json::Error) -> Self {
        Self::Protocol(ProtocolFailure::Undecodable {
            line: error.line(),
            column: error.column(),
        })
    }

    #[must_use]
    pub fn from_status(
        status: u16,
        error_key: Option<String>,
        at_limit: Option<LimitCount>,
    ) -> Self {
        let refusal = Refusal {
            status,
            error_key,
            at_limit,
        };
        match status {
            401 => Self::Unauthorised,
            403 if refusal.error_key.as_deref() == Some(APPROVAL_POLICY_DENIED) => {
                Self::PolicyDenied
            },
            403 => Self::Forbidden(refusal),
            404 => Self::NotFound(refusal),
            413 | 415 | 429 => Self::LimitRefused(LimitRefusal::Instance(refusal)),
            426 => Self::BelowMinimumVersion,
            _ => Self::Protocol(ProtocolFailure::UnexpectedStatus(refusal)),
        }
    }

    #[must_use]
    pub const fn is_transient(&self) -> bool {
        match self {
            Self::Transport { .. } => true,
            Self::Protocol(ProtocolFailure::UnexpectedStatus(refusal)) => refusal.status >= 500,
            _ => false,
        }
    }
}
