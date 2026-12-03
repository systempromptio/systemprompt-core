//! The relay's request and response bodies. Each derives both directions so
//! a client decodes exactly what the server wrote.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::UserId;
use systemprompt_relay::ids::{PairingId, PeerId, PeerKind, RelayDeviceId};

/// `POST /pairings`: the token a desktop shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingCreated {
    pub pairing_id: PairingId,
    pub token: String,
    pub expires_at: DateTime<Utc>,
}

/// `POST /pairings/claim`: a phone redeeming the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimRequest {
    pub token: String,
    pub peer_id: PeerId,
    #[serde(default)]
    pub name: String,
}

/// The phone's device and the credential that opens its socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claimed {
    pub device_id: RelayDeviceId,
    pub peer_id: PeerId,
    pub credential: String,
}

/// One live device of the person, with whether it holds a socket now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceView {
    pub id: RelayDeviceId,
    pub kind: PeerKind,
    pub peer_id: PeerId,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub online: bool,
}

/// `POST /mobile/token`: the code, its PKCE verifier and the phone's peer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MobileTokenRequest {
    pub code: String,
    pub code_verifier: String,
    pub peer_id: PeerId,
}

/// The account a phone's token names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileAccountView {
    pub id: UserId,
    pub email: String,
    pub name: String,
}

/// A fresh device-bound token for the phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileSessionAnswer {
    pub token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub device_id: RelayDeviceId,
    pub account: MobileAccountView,
}

/// The exchange's answer: the long-lived mobile credential and a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileSignedIn {
    pub credential: String,
    pub peer_id: PeerId,
    #[serde(flatten)]
    pub session: MobileSessionAnswer,
}

/// `GET /mobile/session`: which account and device a token is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileSessionView {
    pub user_id: UserId,
    pub email: String,
    pub name: String,
    pub device_id: RelayDeviceId,
    pub expires_at: DateTime<Utc>,
}

/// What the phone reads before it signs in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileDiscovery {
    pub version: u8,
    pub display_name: String,
    pub redirect_uri: String,
    pub authorize_path: String,
    pub token_path: String,
    pub refresh_path: String,
    pub session_path: String,
    pub revoke_path: String,
    pub device_socket_path: String,
    pub code_challenge_methods: Vec<String>,
}

/// Every refusal's body: a stable key and a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayErrorBody {
    pub error: String,
    pub message: String,
}
