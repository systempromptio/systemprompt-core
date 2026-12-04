//! [`SessionGrants`]: how a `Remote` session's pump answers a held call the
//! owner allowed for the session.
//!
//! A grant is re-checked against governance before it answers a call, and the
//! governance watch exists only on a host that sealed its host seeds. A start
//! from a route carries the [`ApprovalDecider`] that host provides; a start
//! from the schedule fire job, whose context is refused host-sealed values,
//! carries none, and every call that session holds waits for its owner.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::approvals::ApprovalDecider;

/// How a `Remote` session's held calls may be answered from a session grant.
#[derive(Debug, Clone)]
pub enum SessionGrants {
    Checked(ApprovalDecider),
    OwnerDecides,
}
