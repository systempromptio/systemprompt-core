//! A channel's messages, already unwrapped from their envelopes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;

use crate::error::{PairingRejection, RemoteError, RemoteResult};

/// The handshake's view of a channel: send and receive Noise messages.
pub trait Wire: Send {
    fn send(&mut self, message: Vec<u8>) -> impl Future<Output = RemoteResult<()>> + Send;
    fn receive(&mut self) -> impl Future<Output = RemoteResult<Vec<u8>>> + Send;
    // Why: only the desktop's new channel hands a message back; it runs beside the
    // live one, whose envelopes it may see first.
    fn rejects(&self) -> bool {
        false
    }
    fn reject(&mut self) {}
}

// Why: a close frame's payload is its reason code; `pairing:<reason>` is the
// desktop refusing a pairing.
pub fn closed(payload: &[u8]) -> RemoteError {
    let reason = std::str::from_utf8(payload).unwrap_or("unknown");
    reason
        .strip_prefix("pairing:")
        .and_then(PairingRejection::parse)
        .map_or_else(
            || RemoteError::closed(reason),
            |reason| RemoteError::PairingRejected { reason },
        )
}
