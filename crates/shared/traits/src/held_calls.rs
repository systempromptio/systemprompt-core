//! Whether a remote role may send a `tools/call` its owner was asked about.
//!
//! A remote role asks before it calls a tool that needs approval: the
//! instance holds the call for the role's owner, keyed by the role's call id,
//! with the managed MCP server and tool it would run. The MCP proxy, which
//! does not own the held calls, asks this ledger when a role's call to a
//! managed server needs approval. The claim names the role's own session
//! (from its credential), its owner, the held call id the role sent, the
//! server the proxy resolved, the tool the frame names and the arguments it
//! sends.
//!
//! A held call the owner allowed is spent by exactly one call: the one that
//! names its id, its session and owner, the exact server and tool it was
//! held for and the digest of the arguments the owner saw. A call that names
//! a held call is decided by it alone. A standing grant (the owner's allow
//! for the session) admits a call that names no held call, for the exact
//! server and tool, while the session is live; it is not spent and ends
//! with the session. Every other claim is refused with a named reason, and a
//! ledger that cannot be read is an error the proxy refuses on. The ledger
//! is conferred on the kernel's MCP proxy under its reserved row, so no other
//! member can stand in for it.
//!
//! A claim names its holder: a remote role's session ([`HeldHolder::Session`],
//! from its credential) or a caller with no session ([`HeldHolder::Caller`],
//! an A2A runtime or a direct MCP client), whose held calls are bound to the
//! caller, the server, the tool and the input digest. An allow admits only when
//! the approval decider recorded and sealed it for the call's own requester
//! and its window has not ended; an allow past its window is refused
//! `approval_expired`, one whose seal does not verify `approval_unsealed`,
//! and one recorded by anyone but the requester `approval_other_decider`.
//!
//! [`HeldCallLedger::hold`] is the hold of a caller with no session: it
//! rejoins the caller's open held call for the same server, tool and input or
//! opens one, waits up to the request's hold for its owner's decision, and
//! answers the spent allow, the still-pending call id or the refusal.
//!
//! [`HeldCallLedger::approval_default`] answers the owner's approval default.
//! Under `ask_every_time` the proxy holds a call the governance chain would
//! forward, as it holds a pending one; a ledger that cannot read the value is
//! an error, and the proxy then holds the call rather than forward it.
//!
//! [`DriveHeldWrites`] is the same ledger as the document routes consult it
//! for a remote role's Drive write, conferred on the files surface under its
//! own reserved row, so that surface reads it and no other member does.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_identifiers::{CallId, ContextId, McpServerId, McpToolName, UserId};

use crate::approval_default::ApprovalDefault;
use crate::repository::BoxedSource;

/// Who holds a held call: a remote role's session, or a caller with no
/// session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldHolder<'a> {
    Session(&'a ContextId),
    Caller,
}

/// One call the proxy asks the ledger to admit.
#[derive(Debug, Clone, Copy)]
pub struct HeldCallClaim<'a> {
    pub holder: HeldHolder<'a>,
    pub owner: &'a UserId,
    pub call_id: Option<&'a CallId>,
    pub server: &'a McpServerId,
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
    Expired,
    Unsealed,
    OtherDecider,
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
            Self::Expired => "approval_expired",
            Self::Unsealed => "approval_unsealed",
            Self::OtherDecider => "approval_other_decider",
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

/// A governed call of a caller with no session that the chain held for its
/// owner's approval.
#[derive(Debug, Clone, Copy)]
pub struct HoldRequest<'a> {
    pub owner: &'a UserId,
    pub server: &'a McpServerId,
    pub tool: &'a McpToolName,
    // JSON: the tool's arguments as the caller sends them, whose schema the
    // MCP server owns.
    pub arguments: &'a serde_json::Value,
    pub rule: &'a str,
    pub wait: Duration,
    pub expiry: Duration,
}

/// What the ledger answered for a hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoldOutcome {
    Admitted(CallId),
    Pending(CallId),
    Refused(HeldCallRefusal),
}

/// The ledger of held calls, as the MCP proxy consults it.
///
/// `#[async_trait]` because the proxy holds it as `Arc<dyn HeldCallLedger>`.
#[async_trait]
pub trait HeldCallLedger: Send + Sync {
    async fn admit(&self, claim: HeldCallClaim<'_>) -> Result<HeldCallAdmission, BoxedSource>;

    async fn hold(&self, request: HoldRequest<'_>) -> Result<HoldOutcome, BoxedSource>;

    async fn approval_default(&self, owner: &UserId) -> Result<ApprovalDefault, BoxedSource>;
}

pub type DynHeldCallLedger = Arc<dyn HeldCallLedger>;

/// The held-call ledger as the document routes consult it for a remote role's
/// Drive write.
#[derive(Clone)]
pub struct DriveHeldWrites(DynHeldCallLedger);

impl DriveHeldWrites {
    #[must_use]
    pub const fn new(ledger: DynHeldCallLedger) -> Self {
        Self(ledger)
    }

    #[must_use]
    pub fn ledger(&self) -> &dyn HeldCallLedger {
        self.0.as_ref()
    }
}

impl std::fmt::Debug for DriveHeldWrites {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DriveHeldWrites").finish_non_exhaustive()
    }
}
