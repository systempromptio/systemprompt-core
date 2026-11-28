//! Approvals a person answers for a session: the caller's pending held calls,
//! one held call, and the decision.
//!
//! The held call is the governance approval store's row, keyed by call id.
//! A held call belongs to the session whose log carries its
//! `approval_requested` event, and only that session's owner sees or decides
//! it. The store records a decision with
//! `UPDATE ... WHERE status = 'pending' AND expires_at > NOW()`, so the
//! database decides which decision wins: [`ApprovalService::decide`] reports
//! the first as `Recorded` and every later one as `AlreadyDecided` or
//! `Expired` with the outcome the store holds. A request no one answered in
//! time is marked `expired` by [`ApprovalTimeoutJob`] (or by the decision
//! that finds it past its time) and denies.
//!
//! What a decider is shown is built by the instance, from the store's row and
//! the session's record; the summary is the audit redaction of the input,
//! never the raw arguments.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod job;
mod repository;
mod service;

pub use job::ApprovalTimeoutJob;
pub use repository::{ApprovalLinkRepository, ExpiredApproval};
pub use service::{APPROVAL_REQUESTED_KIND, ApprovalService};
