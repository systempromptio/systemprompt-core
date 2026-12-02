//! The collab routes' wire shapes: standard base64 for binary payloads,
//! and the join, update and leave answers read into typed values.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{DocumentEditSessionId, DocumentProposalId, DocumentRevisionId};
use systemprompt_models::documents::AccessLevel;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[must_use]
pub(crate) fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (k, byte)| n | (u32::from(*byte) << (16 - 8 * k)));
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(char::from(ALPHABET[((n >> (18 - 6 * k)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[must_use]
pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim().trim_end_matches('=');
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut n = 0u32;
    let mut bits = 0;
    for byte in text.bytes() {
        let value = ALPHABET.iter().position(|c| *c == byte)? as u32;
        n = (n << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((n >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

/// How a client joins a live document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollabJoinMode {
    Edit,
    Comment,
    View,
}

#[derive(Serialize)]
pub(super) struct CollabJoinBody {
    pub(super) mode: CollabJoinMode,
}

#[derive(Serialize)]
pub(super) struct SessionBody<'a> {
    pub(super) session_id: &'a DocumentEditSessionId,
}

#[derive(Deserialize)]
pub(super) struct CollabJoinedJson {
    pub(super) protocol: u32,
    pub(super) session_id: DocumentEditSessionId,
    pub(super) snapshot_b64: String,
    pub(super) vv: String,
    pub(super) seq: i64,
    pub(super) head_revision: Option<DocumentRevisionId>,
    pub(super) engine: String,
    pub(super) wire_version: String,
    pub(super) model: String,
    pub(super) model_version: u32,
    pub(super) level: AccessLevel,
    pub(super) peer_id: u64,
}

/// A joined edit session: the snapshot to open a replica from, the engine
/// peer it must write under and the caller's access level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollabJoined {
    pub protocol: u32,
    pub session_id: DocumentEditSessionId,
    pub snapshot: Vec<u8>,
    pub version: Vec<u8>,
    pub seq: i64,
    pub head_revision: Option<DocumentRevisionId>,
    pub engine: String,
    pub wire_version: String,
    pub model: String,
    pub model_version: u32,
    pub level: AccessLevel,
    pub peer_id: u64,
}

#[derive(Deserialize)]
pub(super) struct CollabAppliedJson {
    pub(super) seq: i64,
    pub(super) vv: String,
    pub(super) missing_b64: Option<String>,
}

/// An accepted update: its sequence number, the session's version after it
/// and the operations the sent version lacked, when it lacked any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollabApplied {
    pub seq: i64,
    pub version: Vec<u8>,
    pub missing: Option<Vec<u8>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum CheckpointJson {
    Unchanged,
    Committed,
    Conflict,
}

#[derive(Deserialize)]
pub(super) struct CollabLeftJson {
    pub(super) closed: bool,
    pub(super) checkpoint: CheckpointJson,
    pub(super) checkpoint_revision: Option<DocumentRevisionId>,
    pub(super) head_revision: Option<DocumentRevisionId>,
    pub(super) proposal_id: Option<DocumentProposalId>,
}

/// What leaving saved: nothing, a revision, or a proposal beside a head that
/// moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollabCheckpoint {
    Unchanged,
    Committed(Option<DocumentRevisionId>),
    Conflict {
        head: Option<DocumentRevisionId>,
        proposal: Option<DocumentProposalId>,
    },
}

/// The answer to leaving: whether the session closed and what it saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollabLeft {
    pub closed: bool,
    pub checkpoint: CollabCheckpoint,
}

impl From<CollabLeftJson> for CollabLeft {
    fn from(left: CollabLeftJson) -> Self {
        let checkpoint = match left.checkpoint {
            CheckpointJson::Unchanged => CollabCheckpoint::Unchanged,
            CheckpointJson::Committed => CollabCheckpoint::Committed(left.checkpoint_revision),
            CheckpointJson::Conflict => CollabCheckpoint::Conflict {
                head: left.head_revision,
                proposal: left.proposal_id,
            },
        };
        Self {
            closed: left.closed,
            checkpoint,
        }
    }
}

/// The answer to an awareness post: whether it was relayed and when it lapses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct CollabAwarenessPosted {
    pub published: bool,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Deserialize, Default)]
pub(super) struct FailureJson {
    pub(super) error_key: Option<String>,
    pub(super) details: Option<String>,
    pub(super) retry_after_ms: Option<u64>,
}
