//! Approvals a person answers for a session: the caller's pending held calls,
//! one held call, and the decision.
//!
//! The held call is the governance approval store's row, keyed by call id.
//! A held call belongs to the session recorded on its approval row, set by
//! the instance and never read from a session's log, and only that
//! session's owner sees or decides it; to anyone else it does not exist. A
//! person's allow is checked against governance first ([`DecisionPolicy`]). The
//! decider seals every allow it records ([`DecisionSealer`]), and the store
//! records a decision with `UPDATE ... WHERE status = 'pending' AND
//! expires_at > NOW()`, so the database decides which decision wins:
//! [`ApprovalDecider::decide`] reports the first as `Recorded` and every later
//! one as `AlreadyDecided` or `Expired` with the outcome the store holds. A
//! request no one answered in time is marked `expired` by
//! [`ApprovalTimeoutJob`] (or by the decision that finds it past its time) and
//! denies.
//!
//! A remote role's `tools/call` that needs approval is admitted by
//! [`HeldCalls`], the ledger the MCP proxy consults: it spends the allow of
//! the held call the role names once, bound to that call's session, owner,
//! managed MCP server, tool and arguments, inside the allow's window and only
//! when its seal verifies, or finds the session's standing grant for that
//! exact server and tool while the session is live. A caller with no session
//! is held through the same ledger ([`HeldCalls`]'s `hold`).
//!
//! The owner is notified when a call is held, on every path, and only the
//! owner sees that notice ([`HeldCallVisibility`]); deciding, expiring or
//! timing out the held call marks the notice read.
//!
//! A settings proposal (`propose_settings_change`) is always held for the
//! person the agent runs for and applied by that person's allow, once
//! ([`ApprovalService::hold_settings_proposal`]).
//!
//! What a decider is shown is built by the instance, from the store's row and
//! the session's record; the summary is the audit redaction of the input,
//! never the raw arguments.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod job;
mod ledger;
mod policy;
mod repository;
mod service;
mod visibility;

pub use job::ApprovalTimeoutJob;
pub use ledger::HeldCalls;
pub use policy::DecisionPolicy;
pub use repository::{
    ApprovalLinkRepository, HeldCallRow, HeldCallScope, SessionLink, StandingAllow,
};
pub use service::{
    APPROVAL_REQUESTED_KIND, ApprovalDecider, ApprovalService, DecisionClock, DecisionSealer,
    PROPOSAL_RULE, ProposalHold, ProposalHoldError,
};
pub use visibility::HeldCallVisibility;
