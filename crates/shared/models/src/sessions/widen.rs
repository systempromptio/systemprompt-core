//! The request to widen a session's sandbox policy by one path or one
//! destination.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{CallId, ContextId};

use super::path::AbsolutePath;

/// A network destination a sandbox may reach: a host name or address and a
/// port. A policy allowlist is a list of these.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkDestination {
    pub host: String,
    pub port: u16,
}

/// The access a path grant gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathAccess {
    Read,
    Write,
}

/// One addition to a sandbox policy. A widening adds exactly one thing; it
/// never removes a restriction wholesale.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PolicyWidening {
    /// An absolute path, at the named access.
    Path {
        path: AbsolutePath,
        access: PathAccess,
    },
    Destination(NetworkDestination),
}

/// Raised when the sandbox denies an effect: a request to extend the
/// session's policy for this session only. It is answered like any approval
/// (owner only, a timeout denies), and an allowed widening is still bounded
/// by what the instance allows: it cannot exceed the instance's ceiling
/// (`InstanceSandboxCeiling` and `SandboxPolicy::widen` in the engine).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WidenPolicyRequest {
    pub context_id: ContextId,
    /// The approval this request is answered through.
    pub call_id: CallId,
    pub widening: PolicyWidening,
}
