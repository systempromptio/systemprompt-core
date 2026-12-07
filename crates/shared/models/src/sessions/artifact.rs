//! The artifact a session's working pane holds, as its custom event carries
//! it, with the body when it fits the payload's cap.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use systemprompt_identifiers::ArtifactId;

/// An artifact the agent built or changed in the session's working pane.
///
/// `body` is the artifact's body at `version` when its JSON encoding is at
/// most [`ARTIFACT_BODY_CAP_BYTES`], and absent otherwise; a reader without
/// it shows the reference. A field this build does not know is ignored, so a
/// later field reaches an older reader as the reference it already shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactUpdatedPayload {
    pub artifact_id: ArtifactId,
    pub kind: String,
    pub title: String,
    pub version: u32,
    // JSON: the session's `ArtifactBody`; this wire builds without the models
    // crate's `session` feature that defines it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
}

pub const ARTIFACT_BODY_CAP_BYTES: usize = 64 * 1024;

impl ArtifactUpdatedPayload {
    // JSON: the body as the payload carries it, when within the cap.
    #[must_use]
    pub fn capped_body<T: Serialize>(body: &T) -> Option<Value> {
        let encoded = serde_json::to_vec(body).ok()?;
        if encoded.len() > ARTIFACT_BODY_CAP_BYTES {
            return None;
        }
        serde_json::from_slice(&encoded).ok()
    }
}
