//! Remote sessions: the isolation level between them, what each works on,
//! and the `error_key` of a start refused at a session cap:
//! [`REMOTE_USER_AT_LIMIT`] when the caller already holds as many `Remote`
//! sessions as the per-user cap allows (ending one frees a place), and
//! [`REMOTE_NODE_AT_LIMIT`] when the node runs as many roles as it may.
//! A released session that cannot resume is ended with
//! [`REMOTE_STATE_LOST`] (its node no longer holds its state), and a
//! command that needs a running role is refused [`REMOTE_NOT_RUNNING`] while
//! the session is released; only a message or a cancel reaches it then. A
//! message that reaches a node other than the one keeping a released
//! session's state is refused [`REMOTE_OTHER_NODE`] and the session stays
//! released. A start naming an agent the caller's catalogue does not offer is
//! refused [`AGENT_NOT_AVAILABLE`] before it takes a place under the cap.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{AgentName, ContextId, MessageId, ModelId};

use super::control::ResourceRef;
use super::mode::ExecutionMode;
use crate::ai::{ApprovalStance, EffortLevel};

pub const REMOTE_USER_AT_LIMIT: &str = "remote_user_at_limit";
pub const REMOTE_NODE_AT_LIMIT: &str = "remote_node_at_limit";
pub const REMOTE_STATE_LOST: &str = "remote_state_lost";
pub const REMOTE_NOT_RUNNING: &str = "remote_not_running";
pub const REMOTE_OTHER_NODE: &str = "remote_other_node";
pub const AGENT_NOT_AVAILABLE: &str = "agent_not_available";

/// How strongly one `Remote` session is separated from another: a typed
/// deployment setting.
///
/// `Sandbox` is the floor and is applied at every level; the stronger levels
/// add to it, never replace it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteIsolation {
    Sandbox,
    Container,
    MicroVm,
}

/// A repository the user has connected, cloned at a named ref into the
/// session's own sandbox with a credential scoped to that session.
///
/// Changes leave as a branch or a patch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepositoryCheckout {
    pub repository: String,
    pub git_ref: String,
}

/// What a `Remote` session works on. The sandbox policy over it, and its
/// network egress, are the instance's, never the user's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorkspaceSource {
    None,
    RepositoryCheckout(RepositoryCheckout),
    UploadedBundle { upload_ids: Vec<String> },
}

/// `POST` [`crate::ApiPaths::SESSIONS_REMOTE`]: start a `Remote` session as the
/// caller.
///
/// A surface that cannot start `Remote` is refused with its
/// [`super::ModeUnavailable`] reason. `message_id` is the client's key for
/// the start and the opening prompt's id in the log: a start sent again by the
/// same caller under the same id answers the session the first one started,
/// and takes no second session or cap place. `model` names the model the
/// session's role runs on; none leaves the agent's own. `effort` names the
/// reasoning effort level (as the model card lists it, `default` for the
/// provider's own) the role's prompts take; none leaves the session's. The
/// instance trims both, refuses a blank or overlong model and an overlong
/// level, and reads a blank level as none. `activate` names tools (wildcard
/// patterns) the agent defers that the role's session loads from its first
/// prompt on; none loads only what the agent sends eagerly. `agent` names
/// the agent the role runs; none runs the instance's default agent.
/// `resume_agent` matters only when `agent` is the engine's `plan` agent: it
/// is the agent the session continues as once the person accepts the plan;
/// absent, the engine picks the session's last other agent, then the default.
/// `approval` is how the role's session answers a tool call its rules would
/// ask about (`allow` goes ahead without asking; a deny rule still denies);
/// none leaves the session's, which asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartRemoteSessionRequest {
    pub message_id: MessageId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_agent: Option<AgentName>,
    pub prompt: String,
    pub workspace: WorkspaceSource,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context: Vec<ResourceRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<EffortLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<ApprovalStance>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub activate: Vec<String>,
}

/// The started session. `mode` is always `Remote`; it is returned so the
/// client records what the instance recorded rather than what it asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartRemoteSessionResponse {
    pub context_id: ContextId,
    pub mode: ExecutionMode,
    pub isolation: RemoteIsolation,
}

pub const ROLE_PURPOSE_PREFIX: &str = "remote-session:";

#[must_use]
pub fn role_purpose(context_id: &ContextId) -> String {
    format!("{ROLE_PURPOSE_PREFIX}{context_id}")
}

#[must_use]
pub fn is_role_purpose(purpose: &str) -> bool {
    purpose.starts_with(ROLE_PURPOSE_PREFIX)
}

#[must_use]
pub fn role_context(purpose: &str) -> Option<ContextId> {
    purpose
        .strip_prefix(ROLE_PURPOSE_PREFIX)
        .and_then(|context| ContextId::try_new(context.to_owned()).ok())
}
