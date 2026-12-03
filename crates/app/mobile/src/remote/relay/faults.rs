//! The protocol crate's and the relay's failures, named as [`LinkFault`]s.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_remote::error::{
    DecryptStage, PairingRejection as ProtocolRejection, RemoteError,
};

use crate::remote::link::{LinkFault, PairingRejection, RemoteAnswer, RemoteRefusal};

const ABNORMAL: u16 = 1006;
const NORMAL: u16 = 1000;
const REVOKED: u16 = 4003;

pub(super) const fn rejection(reason: ProtocolRejection) -> PairingRejection {
    match reason {
        ProtocolRejection::Expired => PairingRejection::Expired,
        ProtocolRejection::Token => PairingRejection::Token,
        ProtocolRejection::Instance => PairingRejection::Instance,
        ProtocolRejection::Used => PairingRejection::Used,
        ProtocolRejection::Cancelled => PairingRejection::Cancelled,
    }
}

// Why: the relay link reports a closed socket as `relay:<code>`.
pub(super) fn relay_close(error: &RemoteError) -> Option<u16> {
    match error {
        RemoteError::Closed { reason } => reason
            .strip_prefix("relay:")
            .and_then(|code| code.parse().ok()),
        _ => None,
    }
}

pub(super) fn link_fault(error: &RemoteError) -> LinkFault {
    match error {
        RemoteError::Handshake { .. } => LinkFault::Handshake,
        RemoteError::Decrypt { .. } => LinkFault::Decrypt,
        RemoteError::KeyMismatch { .. } => LinkFault::KeyMismatch,
        RemoteError::Incompatible { .. } => LinkFault::Incompatible,
        RemoteError::PairingRejected { reason } => LinkFault::PairingRejected {
            rejection: rejection(*reason),
        },
        RemoteError::Malformed { .. } => LinkFault::Malformed,
        RemoteError::Replay { .. } => LinkFault::Replay,
        RemoteError::ResumeFailed { .. } => LinkFault::ResumeFailed,
        RemoteError::StreamReset { .. } => LinkFault::StreamReset,
        RemoteError::Closed { .. } => LinkFault::Closed {
            code: relay_close(error).unwrap_or(ABNORMAL),
        },
    }
}

// Why: on a reconnect the phone already pins the desktop's key, so a welcome
// that does not open under it is a desktop holding another key.
pub(super) fn reconnect_fault(error: &RemoteError) -> LinkFault {
    match error {
        RemoteError::Decrypt {
            stage: DecryptStage::Handshake,
        } => LinkFault::KeyMismatch,
        other => link_fault(other),
    }
}

// Why: a desktop that ends the session because the phone was unpaired or
// revoked reads as the relay's revoked close; any other end redials.
pub(super) fn session_close(reason: &str) -> u16 {
    if reason.contains("unpaired") || reason.contains("revoked") {
        REVOKED
    } else {
        NORMAL
    }
}

pub(super) const fn is_revoked(code: u16) -> bool {
    code == REVOKED
}

pub(super) fn claim_refusal(status: u16, key: &str) -> LinkFault {
    let rejection = match key {
        "pairing_used" => PairingRejection::Used,
        "pairing_expired" => PairingRejection::Expired,
        "pairing_unknown" => PairingRejection::Token,
        "device_limit" => PairingRejection::DeviceLimit,
        "peer_taken" => PairingRejection::PeerTaken,
        _ => return LinkFault::Relay { status },
    };
    LinkFault::PairingRejected { rejection }
}

// Why: the desktop answers 200 with a [`RemoteAnswer`]; a bare status still
// names the refusal it stands for.
pub(super) fn answer(status: Option<u16>, body: &[u8]) -> Result<RemoteAnswer, LinkFault> {
    let reason = match status {
        Some(200) => {
            return serde_json::from_slice(body).map_err(|_unreadable| LinkFault::Malformed);
        },
        Some(403) => RemoteRefusal::NotAllowed,
        Some(404) => RemoteRefusal::UnknownSession,
        Some(409) => RemoteRefusal::AlreadySettled,
        Some(429 | 503) => RemoteRefusal::Busy,
        Some(400 | 405 | 501) => RemoteRefusal::UnknownRequest,
        _ => return Err(LinkFault::Malformed),
    };
    Ok(RemoteAnswer::Refused { reason })
}
