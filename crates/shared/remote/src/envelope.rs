//! What the relay sees: one WebSocket binary message per envelope.
//!
//! `version (1) | to (16) | from (16) | seq (u32 BE) | ciphertext`, the layout
//! of relay-protocol.md.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::bytes::{read_u32, write_u32};
use crate::error::{MalformedPart, RemoteError, RemoteResult};
use crate::ids::{PEER_ID_LENGTH, PeerId};
use crate::noise::MAX_MESSAGE;

pub const ENVELOPE_VERSION: u8 = 1;
pub const ENVELOPE_HEADER_LENGTH: usize = 37;
pub const ENVELOPE_MAX_LENGTH: usize = ENVELOPE_HEADER_LENGTH + MAX_MESSAGE;

/// One relay envelope: the routing header and an opaque Noise message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub to: PeerId,
    pub from: PeerId,
    pub seq: u32,
    pub ciphertext: Vec<u8>,
}

impl Envelope {
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = vec![0u8; ENVELOPE_HEADER_LENGTH + self.ciphertext.len()];
        bytes[0] = ENVELOPE_VERSION;
        bytes[1..17].copy_from_slice(self.to.as_bytes());
        bytes[17..33].copy_from_slice(self.from.as_bytes());
        write_u32(&mut bytes, 33, self.seq);
        bytes[ENVELOPE_HEADER_LENGTH..].copy_from_slice(&self.ciphertext);
        bytes
    }

    pub fn decode(bytes: &[u8]) -> RemoteResult<Self> {
        let malformed = |message: String| RemoteError::malformed(MalformedPart::Envelope, message);
        if bytes.len() < ENVELOPE_HEADER_LENGTH + 1 {
            return Err(malformed("too short".to_owned()));
        }
        if bytes.len() > ENVELOPE_MAX_LENGTH {
            return Err(malformed("too long".to_owned()));
        }
        if bytes[0] != ENVELOPE_VERSION {
            return Err(malformed(format!("unknown envelope version {}", bytes[0])));
        }
        let to = PeerId::from_slice(&bytes[1..=PEER_ID_LENGTH]);
        let from = PeerId::from_slice(&bytes[17..33]);
        let seq = read_u32(bytes, 33);
        match (to, from, seq) {
            (Some(to), Some(from), Some(seq)) => Ok(Self {
                to,
                from,
                seq,
                ciphertext: bytes[ENVELOPE_HEADER_LENGTH..].to_vec(),
            }),
            _ => Err(malformed("too short".to_owned())),
        }
    }
}
