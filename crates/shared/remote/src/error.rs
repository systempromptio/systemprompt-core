//! Every failure the channel reports.
//!
//! None carries key material, a pairing token or plaintext: keys are named by
//! fingerprint and messages are described, never quoted.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

/// Where an authenticated decryption failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecryptStage {
    Handshake,
    Transport,
}

impl fmt::Display for DecryptStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Handshake => "handshake",
            Self::Transport => "transport",
        })
    }
}

/// Why a desktop refuses a pairing, or a phone refuses a QR before dialing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingRejection {
    Expired,
    Token,
    Instance,
    Used,
    Cancelled,
}

impl PairingRejection {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Expired => "expired",
            Self::Token => "token",
            Self::Instance => "instance",
            Self::Used => "used",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::Expired,
            Self::Token,
            Self::Instance,
            Self::Used,
            Self::Cancelled,
        ]
        .into_iter()
        .find(|reason| reason.as_str() == text)
    }
}

impl fmt::Display for PairingRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The structure a `Malformed` failure names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MalformedPart {
    Envelope,
    Frame,
    Pairing,
    Hello,
    Welcome,
    Proof,
    Handshake,
}

impl fmt::Display for MalformedPart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Envelope => "envelope",
            Self::Frame => "frame",
            Self::Pairing => "pairing",
            Self::Hello => "hello",
            Self::Welcome => "welcome",
            Self::Proof => "proof",
            Self::Handshake => "handshake",
        })
    }
}

/// Every failure of the remote channel, as `@dynwork/remote` reports them.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RemoteError {
    #[error("handshake: {message}")]
    Handshake { message: String },
    #[error("decryption failed in the {stage}")]
    Decrypt { stage: DecryptStage },
    #[error("the peer proved key {found}, not the expected one")]
    KeyMismatch {
        expected: Option<String>,
        found: String,
    },
    #[error("incompatible protocol: this side speaks {supported}, the peer {found}")]
    Incompatible { supported: String, found: String },
    #[error("pairing rejected: {reason}")]
    PairingRejected { reason: PairingRejection },
    #[error("malformed {what}: {message}")]
    Malformed {
        what: MalformedPart,
        message: String,
    },
    #[error("replay: expected {expected}, found {found}")]
    Replay { expected: u32, found: u32 },
    #[error("resume failed: {message}")]
    ResumeFailed { message: String },
    #[error("stream {stream} reset: {code}")]
    StreamReset { stream: u32, code: String },
    #[error("closed: {reason}")]
    Closed { reason: String },
}

impl RemoteError {
    pub fn handshake(message: impl Into<String>) -> Self {
        Self::Handshake {
            message: message.into(),
        }
    }

    pub fn malformed(what: MalformedPart, message: impl Into<String>) -> Self {
        Self::Malformed {
            what,
            message: message.into(),
        }
    }

    pub fn closed(reason: impl Into<String>) -> Self {
        Self::Closed {
            reason: reason.into(),
        }
    }

    pub fn reset(stream: u32, code: impl Into<String>) -> Self {
        Self::StreamReset {
            stream,
            code: code.into(),
        }
    }

    pub fn resume_failed(message: impl Into<String>) -> Self {
        Self::ResumeFailed {
            message: message.into(),
        }
    }

    pub const fn tag(&self) -> &'static str {
        match self {
            Self::Handshake { .. } => "Handshake",
            Self::Decrypt { .. } => "Decrypt",
            Self::KeyMismatch { .. } => "KeyMismatch",
            Self::Incompatible { .. } => "Incompatible",
            Self::PairingRejected { .. } => "PairingRejected",
            Self::Malformed { .. } => "Malformed",
            Self::Replay { .. } => "Replay",
            Self::ResumeFailed { .. } => "ResumeFailed",
            Self::StreamReset { .. } => "StreamReset",
            Self::Closed { .. } => "Closed",
        }
    }

    pub const fn is_decrypt(&self) -> bool {
        matches!(self, Self::Decrypt { .. })
    }
}

pub type RemoteResult<T> = Result<T, RemoteError>;
