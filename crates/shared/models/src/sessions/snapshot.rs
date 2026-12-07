//! What the instance adds to a message of a session's `MESSAGES_SNAPSHOT`
//! from the session's own log, beside the AG-UI fields: the times the log
//! recorded for it and, for a tool call, whether it failed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The log's record of one snapshot message or tool call, merged into its
/// JSON object.
///
/// On a text message, `created_at` is its `TEXT_MESSAGE_START` and
/// `completed_at` its `TEXT_MESSAGE_END`. On an entry of a message's
/// `toolCalls`, `created_at` is the call's `TOOL_CALL_START`,
/// `completed_at` its `TOOL_CALL_RESULT` and `failed` the `failed` of its
/// `tool_output` event. Each is the timestamp or value the live event
/// carried, so a client folding the snapshot and one folding the live events
/// hold the same. A field the log does not hold is absent, and an instance
/// that predates these fields sends none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMarks {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<bool>,
}
