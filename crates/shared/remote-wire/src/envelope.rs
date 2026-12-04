//! The relay envelope's layout constants and the size bound the relay enforces.
//!
//! `version (1) | to (16) | from (16) | seq (u32 BE) | ciphertext`, the layout
//! of relay-protocol.md. The ciphertext is one Noise message, at most
//! `MAX_MESSAGE` bytes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub const ENVELOPE_VERSION: u8 = 1;
pub const ENVELOPE_HEADER_LENGTH: usize = 37;
pub const MAX_MESSAGE: usize = 65535;
pub const ENVELOPE_MAX_LENGTH: usize = ENVELOPE_HEADER_LENGTH + MAX_MESSAGE;
