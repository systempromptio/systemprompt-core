//! The wire between the instance and the headless role it starts for a
//! `Remote` session: the lines the role writes and the commands it reads.
//!
//! The role is the same binary's headless runtime, started confined in the
//! instance's sandbox. It writes one [`RemoteRoleLine`] per line on its
//! standard output: the session's AG-UI events in order, each call held for
//! a person with the tool input it would run, and how it ended. It reads one
//! [`RemoteRoleControl`] per line on its standard input. Both sides serialise
//! these types, so the role and the instance cannot drift on the shape.
//!
//! A `tools/call` the role's engine sends after its owner allowed the held
//! call carries that call's id in the request's `_meta` under
//! [`HELD_CALL_META_KEY`]; the MCP proxy spends the allow it names. A held
//! call for a managed MCP server's tool names that server and tool
//! ([`HeldTarget`]); one without a target (any other engine tool) is never
//! admitted at the proxy. A `tools/call` that needs its owner's approval and
//! names no held call is refused with the reason [`APPROVAL_REQUIRED`]; the
//! engine then asks its owner and calls again naming the held call.
//!
//! A remote role's Drive write ([`DriveWrite`]) is held the same way, for the
//! engine's own server ([`ENGINE_SERVER`]) and the write's tool: the role asks
//! with the write as its input, and the request it then sends to the document
//! routes names the held call in the [`HELD_CALL_HEADER`] header. The route
//! rebuilds the same `DriveWrite` from the request, and the held-call ledger
//! admits it only when the two digests match. A Drive write is allowed once
//! only: an allow for the session of one is refused, so the role asks before
//! every write and each names a held call the route can spend.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use systemprompt_identifiers::engine::{PermissionId, QuestionId, SessionId};
use systemprompt_identifiers::{
    AgentName, CallId, DocumentFolderId, DocumentId, DocumentRevisionId, McpServerId, McpToolName,
};

use super::connection::ConnectionStatus;
use super::control::DeskDecision;
use super::mode::ModeUnavailable;
use super::reply::RemoteReply;
use crate::agui::AgUiEvent;
use crate::documents::EditOp;
use crate::documents::client::DriveAnchor;

pub const HELD_CALL_META_KEY: &str = "io.systemprompt/held-call";

pub const HELD_CALL_HEADER: &str = "x-held-call";

pub const ENGINE_SERVER: &str = "engine";

pub const HELD_WRITE_FAILED: &str = "approval_spent_write_failed";

pub const APPROVAL_REQUIRED: &str = "approval_required";

const TARGET_NAME_LIMIT: usize = 128;

/// The managed MCP server and the tool on it that a held call would run.
///
/// The server's id is the one the instance's MCP proxy resolves and the tool
/// name is the one the `tools/call` frame carries. Its governed name
/// (`mcp__<server>__<tool>`) is the name the proxy evaluates the call under.
///
/// A target is well formed when the server and the tool are each 1 to 128
/// ASCII letters, digits, `_`, `-` or `.`, hold no `__` and neither start
/// nor end with `_`: then no two targets share a governed name. The instance
/// opens a held call only for a well-formed target, and binds it by the two
/// fields, never by the governed name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HeldTarget {
    pub server: McpServerId,
    pub tool: McpToolName,
}

fn well_formed(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= TARGET_NAME_LIMIT
        && !name.starts_with('_')
        && !name.ends_with('_')
        && !name.contains("__")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

impl HeldTarget {
    #[must_use]
    pub fn governed_name(&self) -> McpToolName {
        McpToolName::new(format!("mcp__{}__{}", self.server, self.tool))
    }

    #[must_use]
    pub fn is_well_formed(&self) -> bool {
        well_formed(self.server.as_str()) && well_formed(self.tool.as_str())
    }
}

/// A remote role's Drive write, as its owner is asked about it and as the
/// document routes rebuild it from the request they receive.
///
/// Both sides serialise this one type, so the digest of the input the owner
/// allowed and the digest of the write a route is asked to run are taken over
/// the same JSON. Its held target is [`ENGINE_SERVER`] and the write's tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DriveWrite {
    Trash {
        document_id: DocumentId,
    },
    Rename {
        document_id: DocumentId,
        name: String,
    },
    Move {
        document_id: DocumentId,
        folder_id: Option<DocumentFolderId>,
    },
    Create {
        name: String,
        template_id: String,
        folder_id: Option<DocumentFolderId>,
    },
    Comment {
        document_id: DocumentId,
        body: String,
        anchor: DriveAnchor,
    },
    ProposeEdit {
        document_id: DocumentId,
        base_revision: Option<DocumentRevisionId>,
        ops: Vec<EditOp>,
        message: Option<String>,
    },
}

impl DriveWrite {
    pub const TOOLS: [&'static str; 6] = [
        "drive_trash",
        "drive_rename",
        "drive_move",
        "drive_create",
        "drive_comment",
        "drive_propose_edit",
    ];

    pub const PERMISSION: &'static str = "drive";

    #[must_use]
    pub const fn tool(&self) -> &'static str {
        match self {
            Self::Trash { .. } => Self::TOOLS[0],
            Self::Rename { .. } => Self::TOOLS[1],
            Self::Move { .. } => Self::TOOLS[2],
            Self::Create { .. } => Self::TOOLS[3],
            Self::Comment { .. } => Self::TOOLS[4],
            Self::ProposeEdit { .. } => Self::TOOLS[5],
        }
    }

    #[must_use]
    pub fn target(&self) -> HeldTarget {
        engine_target(self.tool())
    }

    #[must_use]
    pub fn target_named(tool: &str) -> Option<HeldTarget> {
        Self::TOOLS.contains(&tool).then(|| engine_target(tool))
    }

    #[must_use]
    pub fn is_engine_write(target: &HeldTarget) -> bool {
        Self::is_engine_tool(&target.server, &target.tool)
    }

    #[must_use]
    pub fn is_engine_tool(server: &McpServerId, tool: &McpToolName) -> bool {
        server.as_str() == ENGINE_SERVER && Self::TOOLS.contains(&tool.as_str())
    }
}

fn engine_target(tool: &str) -> HeldTarget {
    HeldTarget {
        server: McpServerId::new(ENGINE_SERVER),
        tool: McpToolName::new(tool),
    }
}

/// How the role ended, as its last line says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteRoleOutcome {
    Completed,
    Failed,
    Refused,
    TimedOut,
    Aborted,
}

/// One line the role writes.
///
/// `TurnEnded` says the turn the role was started for has finished with no
/// call held, no question or desk request open and no command queued, and
/// names the engine session that holds its messages, so the instance can
/// release the role and re-open that session on the next message. `steers`
/// counts the steering and prompt commands the role took from its control
/// feed since it started: a steer the instance forwarded past that count
/// reached a role that had already ended its turn, and the instance sends it
/// to the next launch.
/// `Child` carries one AG-UI event of a child session a sub-task started
/// (`child_session` names it), kept apart from the session's own events: the
/// instance records it in the child's own session.
/// `Refused` is written instead of anything else when the role finds itself
/// unconfined: it never runs a session outside the sandbox it was meant to
/// start in. `Status` names the state of every MCP connection the role's
/// agent reaches, whole: the role writes it at start and whenever one
/// changes, and the instance keeps the latest.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "line", rename_all = "snake_case")]
pub enum RemoteRoleLine {
    Event {
        event: AgUiEvent,
    },
    ApprovalAsked {
        call_id: CallId,
        permission_id: PermissionId,
        tool: String,
        title: String,
        // JSON: the tool input the role's engine runs if the call is allowed.
        input: Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<HeldTarget>,
    },
    TurnEnded {
        session: SessionId,
        steers: u32,
    },
    Finished {
        outcome: RemoteRoleOutcome,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    Refused {
        reason: ModeUnavailable,
    },
    Status {
        connections: Vec<ConnectionStatus>,
    },
    Child {
        child_session: SessionId,
        event: AgUiEvent,
    },
}

/// One command the instance writes to the role's standard input.
///
/// The shape is the headless control stream's own (`do` names the command), so
/// the role reads it with the parser every controlled run uses.
///
/// A `Reply` carries the hash of the input the owner allowed, taken from the
/// held approval; the role's engine refuses an allow whose hash is not its
/// held call's input's. A `Steer` carries the message's `agent` and, for a
/// message that runs as the `plan` agent, the `resume_agent` the session
/// continues as once the plan is accepted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum RemoteRoleControl {
    Steer {
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        activate: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<AgentName>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resume_agent: Option<AgentName>,
    },
    Abort {},
    Reply {
        id: PermissionId,
        reply: RemoteReply,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input_hash: Option<String>,
    },
    Answer {
        id: QuestionId,
        answers: Vec<Vec<String>>,
    },
    Desk {
        id: String,
        decision: DeskDecision,
        #[serde(default)]
        text: String,
    },
    End {},
}
