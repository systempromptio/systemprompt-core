//! The seam to the remote protocol: what the phone asks of its channel to a
//! paired desktop, and what the desktop asks of it in return.
//!
//! The protocol crate (`systemprompt-remote`: envelopes, Noise channels,
//! frames, resume) implements [`DesktopLink`] over the relay; tests and
//! views use a fake. Requests and answers are the plaintext a channel
//! carries; nothing here holds a key.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt::Debug;
use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::engine::{PermissionId, QuestionId, SessionId};

use super::pairing::DesktopPairing;
use crate::model::{PairedEvent, PairedReply};

/// What a link call resolves to.
pub type LinkFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, LinkFault>> + Send + 'a>>;

/// A request the phone sends a paired desktop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RemoteRequest {
    Sync,
    Open {
        session_id: SessionId,
    },
    Prompt {
        session_id: SessionId,
        text: String,
    },
    Answer {
        question_id: QuestionId,
        answers: Vec<Vec<String>>,
    },
    Dismiss {
        question_id: QuestionId,
    },
    Decide {
        permission_id: PermissionId,
        reply: PairedReply,
    },
    Stop {
        session_id: SessionId,
    },
}

/// The desktop's answer to one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum RemoteAnswer {
    Done,
    Refused { reason: RemoteRefusal },
}

/// Why the desktop refused a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum RemoteRefusal {
    UnknownSession,
    UnknownRequest,
    AlreadySettled,
    Busy,
    NotAllowed,
}

/// Why a pairing was refused, by the desktop or the relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum PairingRejection {
    Expired,
    Token,
    Instance,
    Used,
    Cancelled,
    DeviceLimit,
    PeerTaken,
}

/// A channel or relay failure, named without key material or plaintext.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum LinkFault {
    #[error("the handshake failed")]
    Handshake,
    #[error("a message did not decrypt")]
    Decrypt,
    #[error("the desktop proved another key")]
    KeyMismatch,
    #[error("no common protocol version")]
    Incompatible,
    #[error("the pairing was refused")]
    PairingRejected { rejection: PairingRejection },
    #[error("a message did not decode")]
    Malformed,
    #[error("a frame arrived out of order")]
    Replay,
    #[error("the desktop no longer holds the session to resume")]
    ResumeFailed,
    #[error("a stream was reset")]
    StreamReset,
    #[error("the relay refused with status {status}")]
    Relay { status: u16 },
    #[error("the relay could not be reached")]
    Network,
    #[error("the channel closed with code {code}")]
    Closed { code: u16 },
    #[error("no desktop is paired")]
    NotPaired,
    #[error("the paired desktop could not be kept")]
    Vault,
}

/// What the link hears from the desktop or the relay.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkEvent {
    Model(Box<PairedEvent>),
    Closed { code: u16, reason: String },
}

/// One phone's channel to one paired desktop, through the relay.
pub trait DesktopLink: Send + Sync + Debug {
    fn pair(&self, pairing: &DesktopPairing, phone_name: &str) -> LinkFuture<'_, ()>;

    fn connect(&self) -> LinkFuture<'_, ()>;

    fn call(&self, request: RemoteRequest) -> LinkFuture<'_, RemoteAnswer>;

    fn next(&self) -> LinkFuture<'_, Option<LinkEvent>>;

    fn forget(&self) -> LinkFuture<'_, ()>;
}
