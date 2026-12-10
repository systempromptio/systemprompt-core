//! Who keeps a session's record, the session list row, the list filters, and
//! the engine's changes the record carries. A re-launched Remote role is
//! handed them as JSON lines, one change per line, in the file
//! [`ENGINE_CHANGES_FILE`] of its data root.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use systemprompt_identifiers::{AgentName, ContextId, DeviceId, ScheduledJobId};

use super::event::{ClientEvent, SessionCursor};
use super::mode::ExecutionMode;
use super::reference::SessionReference;

/// Who wrote a session's record.
///
/// A `Remote` session is written by the instance, which witnessed it. A local
/// session is reported by the device that ran it; the instance did not
/// witness it, so the record is marked as reported everywhere it is stored
/// and shown. A `Remote` session a schedule started names that schedule.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionProvenance {
    Instance,
    Device { device_id: DeviceId },
    Schedule { schedule_id: ScheduledJobId },
}

impl SessionProvenance {
    #[must_use]
    pub const fn is_device_reported(&self) -> bool {
        matches!(self, Self::Device { .. })
    }
}

/// Which sessions a list keeps by who started them: `Conversation` keeps
/// the ones a person started on the instance or a device (`Instance` and
/// `Device` provenance), `Schedule` the ones a schedule started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionOrigin {
    Conversation,
    Schedule,
}

impl SessionOrigin {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Conversation => "conversation",
            Self::Schedule => "schedule",
        }
    }
}

/// Where a session works: the directory it was opened on, or its own linked
/// working copy of the repository on its own branch.
///
/// A working copy keeps the repository it was made from and the ref and
/// commit it was branched at, so it can still be cleaned up after a restart.
/// `Pending` is a session whose working copy is still being made: it runs
/// nothing until the copy is recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionIsolation {
    #[default]
    None,
    Pending,
    WorkingCopy {
        path: PathBuf,
        branch: String,
        repository: PathBuf,
        base: String,
        base_commit: String,
    },
}

/// Where a session is in its life, as the session list filters it.
///
/// `Released` is a `Remote` session whose last turn finished: it holds no
/// role and no place under the caps, its state is kept on its node, and the
/// next message re-launches it. It is not an end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    AwaitingApproval,
    Idle,
    Offline,
    Completed,
    Failed,
    Cancelled,
    Released,
}

/// One row of the caller's session list. A session is the caller's own:
/// the list never names another user's sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    pub context_id: ContextId,
    pub title: String,
    pub agent: AgentName,
    pub mode: ExecutionMode,
    pub provenance: SessionProvenance,
    pub state: SessionState,
    #[serde(default)]
    pub pending_approvals: u32,
    #[serde(default)]
    pub archived: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// `PUT` [`crate::ApiPaths::SESSION_TITLE_ROUTE`]: name one of the caller's
/// sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenameSessionRequest {
    pub title: String,
}

/// `PUT` [`crate::ApiPaths::SESSION_ARCHIVE_ROUTE`]: archive or restore one
/// of the caller's sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetSessionArchivedRequest {
    pub archived: bool,
}

/// The filters of `GET` [`crate::ApiPaths::SESSIONS`].
///
/// Results are the caller's sessions in every mode, newest first, paged by an
/// opaque cursor. An empty `states` or `modes` means no filter on it.
/// `archived` lists the sessions the caller archived instead of the ones they
/// did not. `schedule` lists only the sessions that schedule started, and
/// `origin` only the conversations or only the scheduled runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionListQuery {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<SessionState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<ExecutionMode>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<ScheduledJobId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<SessionOrigin>,
}

/// One page of the session list; `next_cursor` is absent on the last page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPage {
    pub sessions: Vec<SessionSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// `GET` [`crate::ApiPaths::SESSION_ROUTE`]: what a client needs to open a
/// session.
///
/// `messages` and `state` are the `MESSAGES_SNAPSHOT` and
/// `STATE_SNAPSHOT` events of the redacted client projection
/// ([`ClientEvent`]), never the raw log, so no tool-call argument is
/// served. `cursor` is the last log position the snapshot covers; the
/// client resumes the stream after it. A client deserialises it only from
/// what the instance served, the already-redacted projection. `references`
/// is what the session references up to `cursor`, in the order first
/// recorded.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionDetail {
    pub summary: SessionSummary,
    pub messages: ClientEvent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<ClientEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<SessionCursor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<SessionReference>,
}

pub const ENGINE_CHANGES_FILE: &str = "engine-changes.jsonl";

/// One committed change of the engine's session store, so the record can
/// rebuild the session the engine holds.
///
/// `change` is one committed change, of the root session or of a session
/// below it (a sub-task's). `baseline: true` marks the first change of a
/// baseline, a whole restatement of the root session and every session below
/// it: the project row, then per session, root first and parents before
/// children, its session row, every message and its parts, its todos and its
/// artifacts. The root is the session of the first change after the flag
/// that names one. A reader drops the root's contents and every session below
/// the root, with their contents, before applying it, so a descendant the
/// baseline does not restate is gone. `change` is
/// absent only in what a client is served, which never carries the body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineChangedPayload {
    // JSON: the engine's `store::Change` in its stored encoding; the models
    // sessions module does not depend on the engine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<Value>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub baseline: bool,
}

impl EngineChangedPayload {
    pub fn encode_lines(changes: &[Self]) -> serde_json::Result<Vec<u8>> {
        let mut encoded = Vec::new();
        for change in changes {
            serde_json::to_writer(&mut encoded, change)?;
            encoded.push(b'\n');
        }
        Ok(encoded)
    }

    pub fn decode_lines(text: &str) -> serde_json::Result<Vec<Self>> {
        text.lines()
            .filter(|line| !line.trim().is_empty())
            .map(serde_json::from_str)
            .collect()
    }
}
