//! Fixtures shared by the unit suites.

use systemprompt_relay::envelope::{HEADER_LEN, VERSION};
use systemprompt_relay::ids::PeerId;

pub(crate) fn peer(byte: u8) -> PeerId {
    PeerId::from_bytes([byte; 16])
}

pub(crate) fn envelope(to: PeerId, from: PeerId, ciphertext: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER_LEN + ciphertext.len());
    bytes.push(VERSION);
    bytes.extend_from_slice(to.as_bytes());
    bytes.extend_from_slice(from.as_bytes());
    bytes.extend_from_slice(&7u32.to_be_bytes());
    bytes.extend_from_slice(ciphertext);
    bytes
}
