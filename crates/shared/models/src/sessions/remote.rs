//! Remote sessions: the isolation level between them and what each works on.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{AgentName, ContextId};

use super::mode::ExecutionMode;

/// How strongly one `Remote` session is separated from another: a typed
/// deployment setting. `Sandbox` is the floor and is applied at every
/// level; the stronger levels add to it, never replace it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteIsolation {
    /// The Linux sandbox backend, the same one a Linux desktop uses.
    Sandbox,
    /// One container per session, with the sandbox inside it.
    Container,
    /// One small virtual machine per session, where the hosting offers it.
    MicroVm,
}

/// A repository the user has connected, cloned at a named ref into the
/// session's own sandbox with a credential scoped to that session. Changes
/// leave as a branch or a patch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepositoryCheckout {
    /// The repository as the instance's connector names it.
    pub repository: String,
    /// The branch, tag or commit to check out.
    pub git_ref: String,
}

/// What a `Remote` session works on. The sandbox policy over it, and its
/// network egress, are the instance's, never the user's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorkspaceSource {
    /// A scratch directory only: chat, planning, documents.
    None,
    RepositoryCheckout(RepositoryCheckout),
    /// Files the user uploaded through the instance's upload routes, by id.
    UploadedBundle {
        upload_ids: Vec<String>,
    },
}

/// `POST` [`crate::ApiPaths::SESSIONS_REMOTE`]: start a `Remote` session as
/// the caller. A surface that cannot start `Remote` is refused with its
/// [`super::ModeUnavailable`] reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartRemoteSessionRequest {
    pub agent: AgentName,
    pub prompt: String,
    pub workspace: WorkspaceSource,
}

/// The started session. `mode` is always `Remote`; it is returned so the
/// client records what the instance recorded rather than what it asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartRemoteSessionResponse {
    pub context_id: ContextId,
    pub mode: ExecutionMode,
    pub isolation: RemoteIsolation,
}
