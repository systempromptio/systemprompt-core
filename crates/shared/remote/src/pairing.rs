//! The pairing payload the desktop shows as a QR, and its checks.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use crate::bytes::{from_base64url, to_base64url};
use crate::error::{MalformedPart, PairingRejection, RemoteError, RemoteResult};
use crate::keys::{KEY_LENGTH, PublicKey, random_array};
use crate::protocol::RemoteProtocol;

pub const PROTOCOL_VERSION: u32 = 1;
pub const RELAY_TOKEN_PREFIX: &str = "sprp1_";
pub const TOKEN_LENGTH: usize = 32;

/// The end-to-end pairing secret: 32 random bytes, single use, never sent to
/// the relay.
#[expect(
    missing_copy_implementations,
    reason = "secret material is never copied implicitly"
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PairingToken([u8; TOKEN_LENGTH]);

impl PairingToken {
    pub fn generate() -> RemoteResult<Self> {
        random_array().map(Self)
    }

    pub const fn from_bytes(bytes: [u8; TOKEN_LENGTH]) -> Self {
        Self(bytes)
    }

    pub fn from_slice(bytes: &[u8]) -> Option<Self> {
        <[u8; TOKEN_LENGTH]>::try_from(bytes).ok().map(Self)
    }

    pub const fn as_bytes(&self) -> &[u8; TOKEN_LENGTH] {
        &self.0
    }

    pub fn to_base64url(&self) -> String {
        to_base64url(&self.0)
    }
}

impl std::fmt::Debug for PairingToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PairingToken(..)")
    }
}

/// A pairing as the desktop shows it and the phone scans it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pairing {
    pub v: u32,
    pub instance: String,
    pub desktop_key: PublicKey,
    pub token: PairingToken,
    pub expires: u64,
    pub relay: Option<String>,
}

/// What a fresh pairing is made from.
#[derive(Debug, Clone)]
pub struct PairingRequest {
    pub instance: String,
    pub desktop_key: PublicKey,
    pub now: u64,
    pub ttl_ms: u64,
    pub relay: Option<String>,
}

/// The pairing the desktop shows now, as its accept step reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownPairing {
    pub token: PairingToken,
    pub expires: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairingPayload {
    v: u32,
    instance: String,
    desktop_key: String,
    token: String,
    expires: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    relay: Option<String>,
}

impl Pairing {
    pub fn create(request: PairingRequest) -> RemoteResult<Self> {
        Ok(Self {
            v: PROTOCOL_VERSION,
            instance: request.instance,
            desktop_key: request.desktop_key,
            token: PairingToken::generate()?,
            expires: request.now + request.ttl_ms,
            relay: request.relay,
        })
    }

    pub fn shown(&self) -> ShownPairing {
        ShownPairing {
            token: self.token.clone(),
            expires: self.expires,
        }
    }

    pub fn encode(&self, protocol: &RemoteProtocol) -> String {
        let payload = PairingPayload {
            v: self.v,
            instance: self.instance.clone(),
            desktop_key: to_base64url(self.desktop_key.as_bytes()),
            token: self.token.to_base64url(),
            expires: self.expires,
            relay: self.relay.clone(),
        };
        // Why: discard-ok: a derived struct always serialises.
        let json = serde_json::to_vec(&payload).unwrap_or_default();
        format!("{}{}", protocol.pairing_scheme, to_base64url(&json))
    }

    pub fn parse(text: &str, protocol: &RemoteProtocol, now: u64) -> RemoteResult<Self> {
        let malformed = |message: &str| RemoteError::malformed(MalformedPart::Pairing, message);
        let encoded = text
            .strip_prefix(protocol.pairing_scheme.as_str())
            .ok_or_else(|| malformed("not a pairing code of this protocol"))?;
        let bytes = from_base64url(encoded).ok_or_else(|| malformed("not base64url"))?;
        let payload: PairingPayload = serde_json::from_slice(&bytes)
            .ok()
            .ok_or_else(|| malformed("unexpected payload"))?;
        if payload.v != PROTOCOL_VERSION {
            return Err(RemoteError::Incompatible {
                supported: PROTOCOL_VERSION.to_string(),
                found: payload.v.to_string(),
            });
        }
        let desktop_key = from_base64url(&payload.desktop_key)
            .filter(|key| key.len() == KEY_LENGTH)
            .and_then(|key| PublicKey::from_slice(&key))
            .ok_or_else(|| malformed("desktop key is not 32 bytes"))?;
        let token = from_base64url(&payload.token)
            .and_then(|token| PairingToken::from_slice(&token))
            .ok_or_else(|| malformed("token is not 32 bytes"))?;
        if payload
            .relay
            .as_deref()
            .is_some_and(|relay| !is_relay_token(relay))
        {
            return Err(malformed("relay token is not a pairing token"));
        }
        if !allowed_instance(&payload.instance) {
            return Err(RemoteError::PairingRejected {
                reason: PairingRejection::Instance,
            });
        }
        if payload.expires <= now {
            return Err(RemoteError::PairingRejected {
                reason: PairingRejection::Expired,
            });
        }
        Ok(Self {
            v: payload.v,
            instance: payload.instance,
            desktop_key,
            token,
            expires: payload.expires,
            relay: payload.relay,
        })
    }
}

const fn is_base64url_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'
}

// Why: the relay mints `sprp1_` (its pairing credential prefix) and 32 random
// bytes in base64url, 43 characters.
pub fn is_relay_token(text: &str) -> bool {
    text.strip_prefix(RELAY_TOKEN_PREFIX)
        .is_some_and(|rest| rest.len() == 43 && rest.bytes().all(is_base64url_char))
}

// Why: https anywhere, plain http only on loopback, as the TypeScript's pattern
// allows.
pub fn allowed_instance(instance: &str) -> bool {
    let (secure, rest) = if let Some(rest) = instance.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = instance.strip_prefix("http://") {
        (false, rest)
    } else {
        return false;
    };
    let Some((host, after)) = split_host(rest) else {
        return false;
    };
    if !valid_port_and_path(after) {
        return false;
    }
    secure || ["127.0.0.1", "localhost", "[::1]"].contains(&host.to_ascii_lowercase().as_str())
}

fn split_host(rest: &str) -> Option<(&str, &str)> {
    if rest.starts_with('[') {
        let close = rest.find(']')?;
        let inner = rest.get(1..close)?;
        let valid = !inner.is_empty()
            && inner
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b':' || byte == b'.');
        return valid.then(|| {
            (
                rest.get(..=close).unwrap_or_default(),
                rest.get(close + 1..).unwrap_or_default(),
            )
        });
    }
    let end = rest
        .find(|ch: char| {
            matches!(ch, '/' | '?' | '#' | ':' | '@' | '[' | ']') || ch.is_whitespace()
        })
        .unwrap_or(rest.len());
    (end > 0).then(|| rest.split_at(end))
}

fn valid_port_and_path(after: &str) -> bool {
    let path = if let Some(port) = after.strip_prefix(':') {
        let digits = port.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=5).contains(&digits) {
            return false;
        }
        &port[digits..]
    } else {
        after
    };
    path.is_empty()
        || (path.starts_with('/')
            && !path
                .chars()
                .any(|ch| ch == '?' || ch == '#' || ch.is_whitespace()))
}
