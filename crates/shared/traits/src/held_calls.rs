//! Whether a remote role may send a `tools/call` its owner was asked about.
//!
//! A remote role asks before it calls a tool that needs approval: the
//! instance holds the call for the role's owner, keyed by the role's call id.
//! The MCP proxy, which does not own the held calls, asks this ledger when a
//! role's call to a managed server needs approval. The claim names the
//! role's own session (from its credential), its owner, the held call id the
//! role sent, the server and tool it calls and the arguments it sends.
//!
//! A held call the owner allowed is spent by exactly one call: the one that
//! names its id, its session and owner, the tool it was held for and the
//! digest of the arguments the owner saw. A standing grant (the owner's
//! allow for the session) is not spent; it admits the tool for the rest of
//! that session and ends with it. Every other claim is refused with a named
//! reason, and a ledger that cannot be read is an error the proxy refuses on.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_identifiers::{CallId, ContextId, McpToolName, ServiceName, UserId};

use crate::repository::BoxedSource;

/// One role call the proxy asks the ledger to admit.
#[derive(Debug, Clone, Copy)]
pub struct HeldCallClaim<'a> {
    pub context_id: &'a ContextId,
    pub owner: &'a UserId,
    pub call_id: Option<&'a CallId>,
    pub server: &'a ServiceName,
    pub tool: &'a McpToolName,
    // JSON: the tool's arguments as the role sends them, whose schema the MCP
    // server owns.
    pub arguments: &'a serde_json::Value,
}

/// Why the ledger refused a role call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldCallRefusal {
    Missing,
    Unknown,
    OtherSession,
    OtherTool,
    OtherArguments,
    NotAllowed,
    Denied,
    Spent,
}

impl HeldCallRefusal {
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Missing => "approval_missing",
            Self::Unknown => "approval_unknown",
            Self::OtherSession => "approval_other_session",
            Self::OtherTool => "approval_other_tool",
            Self::OtherArguments => "approval_other_arguments",
            Self::NotAllowed => "approval_not_allowed",
            Self::Denied => "approval_denied",
            Self::Spent => "approval_spent",
        }
    }
}

/// What the ledger decided for a claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldCallAdmission {
    Spent,
    Standing,
    Refused(HeldCallRefusal),
}

/// The ledger of a remote role's held calls, as the MCP proxy consults it.
///
/// `#[async_trait]` because the proxy holds it as `Arc<dyn HeldCallLedger>`.
#[async_trait]
pub trait HeldCallLedger: Send + Sync {
    async fn admit(&self, claim: HeldCallClaim<'_>) -> Result<HeldCallAdmission, BoxedSource>;
}

pub type DynHeldCallLedger = Arc<dyn HeldCallLedger>;
