//! The protocol identity a composing host supplies: the Noise prologue both
//! ends mix into every handshake, and the scheme a pairing code begins with.
//!
//! Core holds no default; two peers interoperate only when they were given the
//! same values.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// The prologue and pairing scheme of one remote-control protocol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteProtocol {
    pub prologue: Vec<u8>,
    pub pairing_scheme: String,
}

impl RemoteProtocol {
    pub fn new(prologue: impl Into<Vec<u8>>, pairing_scheme: impl Into<String>) -> Self {
        Self {
            prologue: prologue.into(),
            pairing_scheme: pairing_scheme.into(),
        }
    }
}
