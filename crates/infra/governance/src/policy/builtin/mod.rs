//! The built-in governance policies.
//!
//! Each is listed in [`BUILTIN_POLICIES`] under a stable id and is enabled by
//! [`super::GovernanceConfig::defaults`]:
//!
//! | id | denies with |
//! |----|-------------|
//! | `secret_scan` | [`DenyReason::SecretLeak`][crate::authz::DenyReason::SecretLeak] |
//! | `scope_check` | [`DenyReason::ScopeViolation`][crate::authz::DenyReason::ScopeViolation] |
//! | `tool_blocklist` | [`DenyReason::ToolBlocked`][crate::authz::DenyReason::ToolBlocked] |
//! | `rate_limit` | [`DenyReason::RateLimitExceeded`][crate::authz::DenyReason::RateLimitExceeded] |
//!
//! A fifth, `require_approval`, is listed but not enabled by `defaults` —
//! it is the only policy that returns
//! [`Decision::Pending`][crate::authz::Decision] rather than an allow or a
//! deny, and it holds nothing until it is given patterns to match.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod rate_limit;
mod require_approval;
mod role_gate;
mod scope_check;
pub(crate) mod secret_scan;
mod tool_blocklist;

use super::registry::BuiltinPolicy;

pub use require_approval::ApprovalSettings;
pub(crate) use require_approval::ID as REQUIRE_APPROVAL_ID;

pub const SECRET_SCAN_ID: &str = "secret_scan";

pub const BUILTIN_POLICY_IDS: &[&str] = &[
    scope_check::ID,
    SECRET_SCAN_ID,
    tool_blocklist::ID,
    rate_limit::ID,
];

pub const BUILTIN_POLICIES: &[BuiltinPolicy] = &[
    scope_check::POLICY,
    secret_scan::POLICY,
    tool_blocklist::POLICY,
    rate_limit::POLICY,
    require_approval::POLICY,
];
