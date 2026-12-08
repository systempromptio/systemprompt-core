//! What the instance adds to a message of a session's `MESSAGES_SNAPSHOT`
//! from the session's own log, beside the AG-UI fields: the times the log
//! recorded for it, how the step that ended a text message finished, and,
//! for a tool call, whether it failed or was refused and the child session
//! it started.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::ContextId;
use systemprompt_identifiers::engine::SessionId;

use super::step::StepUsage;

/// The log's record of one snapshot message or tool call, merged into its
/// JSON object.
///
/// On a text message, `created_at` is its `TEXT_MESSAGE_START` and
/// `completed_at` its `TEXT_MESSAGE_END`; `usage`, `model` and `finish`
/// are the `usage`, `model` and `reason` of the `step_finished` event that
/// names it among its `text_message_ids`. On an entry of a message's
/// `toolCalls`, `created_at` is the call's `TOOL_CALL_START`,
/// `completed_at` its `TOOL_CALL_RESULT`, `failed` the `failed` of its
/// `tool_output` event, `denied` true when a `tool_denied` event names it,
/// and `child_session`, `child_agent`, `child_description` and
/// `child_context` the `child_session`, `agent`, `description` and
/// `child_context` of the `subtask_started`
/// event naming it. Each is the timestamp or value the live event carried,
/// so a client folding the snapshot and one folding the live events hold the
/// same. A field the log does not hold is absent, and an instance
/// that predates these fields sends none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMarks {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denied: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<StepUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_session: Option<SessionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_context: Option<ContextId>,
}
