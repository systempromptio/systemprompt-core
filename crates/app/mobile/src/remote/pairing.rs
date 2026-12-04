//! A desktop's pairing code, scanned from its QR or typed, read and checked
//! before anything is dialed.
//!
//! The text is the protocol crate's pairing payload under the pairing scheme
//! of the [`RemoteProtocol`] the app passes in
//! ([`systemprompt_remote::pairing::Pairing`]): the instance both devices are
//! signed in to, the desktop's static key, the end-to-end token, its expiry
//! and the relay's one-time claim token. That crate refuses an unknown
//! version, an expired code, a key or token of the wrong size, a relay token
//! that is not one, and an instance that is not https (plain http only on
//! loopback); this module names each refusal for the binding. The secrets
//! stay in Rust: the binding sees the pairing as an object with its instance
//! and expiry.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_remote::RemoteError;
use systemprompt_remote::error::PairingRejection as ProtocolRejection;
use systemprompt_remote::pairing::Pairing;
use systemprompt_remote::protocol::RemoteProtocol;

#[uniffi::remote(Record)]
pub struct RemoteProtocol {
    pub prologue: Vec<u8>,
    pub pairing_scheme: String,
}

/// Why a pairing code was refused before dialing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum PairingRefusal {
    #[error("not a pairing code")]
    NotAPairingCode,
    #[error("the pairing code does not decode: {what}")]
    Malformed { what: String },
    #[error("the pairing code speaks version {found}")]
    Incompatible { found: u32 },
    #[error("the pairing code has expired")]
    Expired,
    #[error("the pairing code names an instance the phone does not dial")]
    InstanceRefused,
}

/// A desktop pairing read from its code, its secrets held in Rust.
#[derive(Clone, PartialEq, Eq, uniffi::Object)]
pub struct DesktopPairing {
    pairing: Pairing,
}

impl fmt::Debug for DesktopPairing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DesktopPairing")
            .field("instance", &self.pairing.instance)
            .field("expires_at_ms", &self.pairing.expires)
            .finish_non_exhaustive()
    }
}

#[uniffi::export]
impl DesktopPairing {
    #[must_use]
    pub fn instance(&self) -> String {
        self.pairing.instance.clone()
    }

    #[must_use]
    pub fn expires_at_ms(&self) -> i64 {
        i64::try_from(self.pairing.expires).unwrap_or(i64::MAX)
    }

    #[must_use]
    pub const fn claims_a_relay_device(&self) -> bool {
        self.pairing.relay.is_some()
    }
}

impl DesktopPairing {
    #[must_use]
    pub const fn pairing(&self) -> &Pairing {
        &self.pairing
    }

    #[must_use]
    pub const fn desktop_key(&self) -> &[u8] {
        self.pairing.desktop_key.as_bytes()
    }

    #[must_use]
    pub const fn token(&self) -> &[u8] {
        self.pairing.token.as_bytes()
    }

    #[must_use]
    pub fn relay_token(&self) -> Option<&str> {
        self.pairing.relay.as_deref()
    }
}

#[uniffi::export]
pub fn read_desktop_pairing(
    text: &str,
    protocol: RemoteProtocol,
    now_ms: i64,
) -> Result<Arc<DesktopPairing>, PairingRefusal> {
    let text = text.trim();
    if !text.starts_with(protocol.pairing_scheme.as_str()) {
        return Err(PairingRefusal::NotAPairingCode);
    }
    let now = now_ms.max(0).cast_unsigned();
    Pairing::parse(text, &protocol, now)
        .map(|pairing| Arc::new(DesktopPairing { pairing }))
        .map_err(refusal)
}

fn refusal(error: RemoteError) -> PairingRefusal {
    match error {
        RemoteError::Incompatible { found, .. } => PairingRefusal::Incompatible {
            found: found.parse().unwrap_or(0),
        },
        RemoteError::PairingRejected {
            reason: ProtocolRejection::Expired,
        } => PairingRefusal::Expired,
        RemoteError::PairingRejected {
            reason: ProtocolRejection::Instance,
        } => PairingRefusal::InstanceRefused,
        RemoteError::Malformed { message, .. } => PairingRefusal::Malformed { what: message },
        other => PairingRefusal::Malformed {
            what: other.to_string(),
        },
    }
}
