//! `systemprompt-remote`: the remote-control wire protocol.
//!
//! The relay envelope and a desktop's reading of relay messages over the wire
//! of `systemprompt-remote-wire`, padded frames, device keys and the pairing
//! QR, the Noise XX and IK channels on `snow` under a host-supplied
//! [`RemoteProtocol`], sessions with resume,
//! replay protection and rekeying, stream multiplexing with credit-based flow
//! control, and the channel bookkeeping of both ends. Everything here is a
//! pure state machine or a future over a host-supplied [`session::Wire`] or
//! [`socket::RelayLink`]: no server, network or async runtime.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod bytes;
pub mod channel;
pub mod desktop;
pub mod envelope;
pub mod error;
pub mod frame;
pub mod ids;
pub mod keys;
pub mod mux;
pub mod noise;
pub mod pairing;
pub mod peer;
pub mod phone;
pub mod protocol;
pub mod relay;
pub mod session;
pub mod socket;
pub mod tokens;

pub use error::{DecryptStage, MalformedPart, PairingRejection, RemoteError, RemoteResult};
pub use ids::RemoteSessionId;
pub use keys::{KeyPair, PublicKey, SecretKey};
pub use protocol::RemoteProtocol;
