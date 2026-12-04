//! `systemprompt-remote-wire`: what the remote-control relay and its clients
//! both read.
//!
//! The relay envelope's layout and size bound, the relay's own presence and
//! control messages, and the peer id the relay routes by. No cryptography, no
//! sessions and no device code: the relay links this crate alone, and
//! `systemprompt-remote` builds the end-to-end channel on top of it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod bytes;
pub mod envelope;
pub mod ids;
pub mod relay;

pub use ids::{PEER_ID_LENGTH, PeerId};
