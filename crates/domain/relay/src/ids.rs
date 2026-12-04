//! What the relay routes and stores by: peer ids, device ids, pairing ids,
//! mobile sign-in grant ids and the kind of end a socket belongs to.
//!
//! A peer id is the relay wire crate's: the first 16 bytes of SHA-256 of a
//! peer's static X25519 public key, sent as 32 lowercase hex digits outside
//! the envelope. The relay never sees the key.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use systemprompt_remote_wire::ids::PEER_ID_LENGTH as PEER_ID_LEN;

/// A relay identifier that does not parse.
#[derive(Debug, Clone, Copy, thiserror::Error, PartialEq, Eq)]
pub enum RelayIdError {
    #[error("a peer id is 32 hex digits")]
    PeerId,
    #[error("a device id is a UUID")]
    DeviceId,
    #[error("a pairing id is a UUID")]
    PairingId,
    #[error("a mobile sign-in grant id is a UUID")]
    GrantId,
    #[error("the device kind is `desktop` or `phone`")]
    Kind,
}

pub use systemprompt_remote_wire::ids::PeerId;

// Why: the relay wire crate's parse answers no reason; the relay's callers map
// a refusal to its own error.
pub fn parse_peer_id(text: &str) -> Result<PeerId, RelayIdError> {
    PeerId::parse_hex(text).ok_or(RelayIdError::PeerId)
}

macro_rules! uuid_id {
    ($(#[$doc:meta])* $name:ident, $error:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            #[must_use]
            pub fn generate() -> Self {
                Self(Uuid::new_v4())
            }

            #[must_use]
            pub const fn as_uuid(&self) -> &Uuid {
                &self.0
            }
        }

        impl FromStr for $name {
            type Err = RelayIdError;

            fn from_str(text: &str) -> Result<Self, RelayIdError> {
                Uuid::parse_str(text).map(Self).map_err(|source| {
                    tracing::debug!(error = %source, "identifier is not a UUID");
                    $error
                })
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }

        // Why: the relay tables key rows by the UUID's text, so the id binds as TEXT.
        impl sqlx::Type<sqlx::Postgres> for $name {
            fn type_info() -> sqlx::postgres::PgTypeInfo {
                <String as sqlx::Type<sqlx::Postgres>>::type_info()
            }
        }

        impl sqlx::Encode<'_, sqlx::Postgres> for $name {
            fn encode_by_ref(
                &self,
                buf: &mut sqlx::postgres::PgArgumentBuffer,
            ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
                <String as sqlx::Encode<'_, sqlx::Postgres>>::encode(self.0.to_string(), buf)
            }
        }
    };
}

uuid_id!(RelayDeviceId, RelayIdError::DeviceId);
uuid_id!(PairingId, RelayIdError::PairingId);
uuid_id!(MobileGrantId, RelayIdError::GrantId);

/// Which end of a tunnel a device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PeerKind {
    Desktop,
    Phone,
}

impl PeerKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Phone => "phone",
        }
    }
}

impl FromStr for PeerKind {
    type Err = RelayIdError;

    fn from_str(text: &str) -> Result<Self, RelayIdError> {
        match text {
            "desktop" => Ok(Self::Desktop),
            "phone" => Ok(Self::Phone),
            _ => Err(RelayIdError::Kind),
        }
    }
}

impl fmt::Display for PeerKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
