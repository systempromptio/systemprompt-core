//! The relay's view of an envelope.
//!
//! | offset | size | field        |
//! |--------|------|--------------|
//! | 0      | 1    | `version`    |
//! | 1      | 16   | `to`         |
//! | 17     | 16   | `from`       |
//! | 33     | 4    | `seq`        |
//! | 37     | rest | `ciphertext` |
//!
//! The relay reads `version` and `to`, overwrites `from` with the sender's
//! authenticated peer id, and never parses, logs or keeps `ciphertext` beyond
//! the ring buffer. Its own control frames carry version `0xFF`: presence,
//! and the change hint that tells a desktop to pull a feed again. Every
//! layout constant and both control encodings are the relay wire crate's
//! (`systemprompt-remote-wire`), so the relay and its clients share one wire.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_remote_wire::envelope::{
    ENVELOPE_HEADER_LENGTH, ENVELOPE_MAX_LENGTH, ENVELOPE_VERSION, MAX_MESSAGE,
};
pub use systemprompt_remote_wire::relay::PresenceEvent;
use systemprompt_remote_wire::relay::{
    ControlMessage, PRESENCE_LENGTH, Presence, RELAY_CONTROL_VERSION, RelayControl,
};

use crate::ids::{PEER_ID_LEN, PeerId};

pub const VERSION: u8 = ENVELOPE_VERSION;
pub const HEADER_LEN: usize = ENVELOPE_HEADER_LENGTH;
pub const MAX_CIPHERTEXT: usize = MAX_MESSAGE;
pub const MAX_ENVELOPE: usize = ENVELOPE_MAX_LENGTH;

const TO_AT: usize = 1;
pub const FROM_AT: usize = TO_AT + PEER_ID_LEN;

/// Why an envelope is not routed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RelayEnvelopeError {
    #[error("envelope of {len} bytes exceeds the limit")]
    TooLarge { len: usize },
    #[error("envelope of {len} bytes has no ciphertext")]
    TooShort { len: usize },
    #[error("envelope version {0} is not supported")]
    UnknownVersion(u8),
}

pub fn recipient(envelope: &[u8], max_len: usize) -> Result<PeerId, RelayEnvelopeError> {
    let len = envelope.len();
    if len > max_len.min(MAX_ENVELOPE) {
        return Err(RelayEnvelopeError::TooLarge { len });
    }
    match envelope.first() {
        None => return Err(RelayEnvelopeError::TooShort { len }),
        Some(&version) if version != VERSION => {
            return Err(RelayEnvelopeError::UnknownVersion(version));
        },
        Some(_) => {},
    }
    if len <= HEADER_LEN {
        return Err(RelayEnvelopeError::TooShort { len });
    }
    PeerId::from_slice(&envelope[TO_AT..FROM_AT]).ok_or(RelayEnvelopeError::TooShort { len })
}

pub fn stamp_sender(envelope: &mut [u8], from: PeerId) {
    if let Some(field) = envelope.get_mut(FROM_AT..FROM_AT + PEER_ID_LEN) {
        field.copy_from_slice(from.as_bytes());
    }
}

pub const CONTROL_VERSION: u8 = RELAY_CONTROL_VERSION;
pub const PRESENCE_LEN: usize = PRESENCE_LENGTH;

#[must_use]
pub fn presence(to: PeerId, phone: PeerId, event: PresenceEvent) -> Vec<u8> {
    Presence { to, phone, event }.encode()
}

// Why: a change hint is `0xFF ‖ to ‖ {"t":"<kind>.changed"}`. It is never 34
// bytes long with a valid event byte, so a desktop that only knows presence
// ignores it.
#[must_use]
pub fn changed(to: PeerId, kind: &str) -> Vec<u8> {
    RelayControl {
        to,
        message: ControlMessage::new(format!("{kind}.changed")),
    }
    .encode()
}
