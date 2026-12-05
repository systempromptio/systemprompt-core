//! The reserved CLI path and the kernel's own ones: each held by one owner,
//! with the grants it may request and the claims its commands may make.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::KERNEL_OWNER;
use crate::cli::{CommandClaim, KernelGrant};

/// A CLI path only its owner may claim, with the grants it may request and
/// the claims its commands may make.
///
/// The owner is an extension id, as on a reserved path.
#[derive(Debug, Clone, Copy)]
pub struct ReservedCliPath {
    pub owner: &'static str,
    pub path: &'static [&'static str],
    pub grants: &'static [KernelGrant],
    pub claims: &'static [CommandClaim],
}

pub const KERNEL_CLI_PATHS: &[ReservedCliPath] = &[
    ReservedCliPath {
        owner: KERNEL_OWNER,
        path: &["admin", "mcp"],
        grants: &[KernelGrant::ChildHost],
        claims: &[],
    },
    ReservedCliPath {
        owner: KERNEL_OWNER,
        path: &["admin", "agent-host"],
        grants: &[KernelGrant::ChildHost],
        claims: &[],
    },
];
