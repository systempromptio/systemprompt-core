//! Sessions and the handshakes that attach them to a connection.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod accept;
mod handshake;
mod payloads;
mod state;
mod wire;

pub use accept::{AcceptPolicy, Accepted, accept};
pub use handshake::{Established, PairInput, ReconnectInput, Welcomed, pair, reconnect, welcomed};
pub use payloads::{
    Hello, PROLOGUE, PatternByte, Proof, Refusal, ResumeRequest, SUPPORTED_VERSIONS, Welcome,
};
pub use state::{Session, SessionOptions};
pub use wire::{Wire, closed};
