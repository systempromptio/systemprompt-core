//! The JSON payloads the handshakes carry, field for field.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::{MalformedPart, RemoteError, RemoteResult};
use crate::ids::RemoteSessionId;

pub const PROLOGUE: &[u8] = b"dynwork-remote";
pub const SUPPORTED_VERSIONS: [u32; 1] = [crate::pairing::PROTOCOL_VERSION];

/// The byte before a channel's first Noise message that names the pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PatternByte {
    Xx = 1,
    Ik = 2,
}

/// A phone's request to continue a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeRequest {
    pub session: RemoteSessionId,
    pub received: u32,
}

/// The initiator's first payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub versions: Vec<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<ResumeRequest>,
}

/// Why a responder refused a channel in its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Refusal {
    Version,
    Device,
}

/// The responder's answer: a session, or a refusal with what it speaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Welcome {
    Accepted {
        version: u32,
        session: RemoteSessionId,
        received: u32,
    },
    Refused {
        refused: Refusal,
        versions: Vec<u32>,
    },
}

/// The phone's proof of the end-to-end pairing token, inside XX's third
/// message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof {
    pub token: String,
}

pub(crate) fn encode_json<T: Serialize>(value: &T) -> Vec<u8> {
    // Why: discard-ok: a derived struct always serialises.
    serde_json::to_vec(value).unwrap_or_default()
}

pub(crate) fn decode_json<T: DeserializeOwned>(
    bytes: &[u8],
    what: MalformedPart,
) -> RemoteResult<T> {
    serde_json::from_slice(bytes)
        .ok()
        .ok_or_else(|| RemoteError::malformed(what, "unexpected handshake payload"))
}

pub(crate) fn join_versions(versions: &[u32]) -> String {
    versions
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

pub(crate) fn supported() -> String {
    join_versions(&SUPPORTED_VERSIONS)
}

pub(crate) fn with_pattern(pattern: PatternByte, message: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(message.len() + 1);
    bytes.push(pattern as u8);
    bytes.extend_from_slice(message);
    bytes
}
