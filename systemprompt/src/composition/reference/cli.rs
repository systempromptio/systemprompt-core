//! The reserved CLI paths core members hold, with the grants each may
//! request and the claims its commands may make; the kernel's own paths are
//! the extension crate's.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::cli::{CommandClaim, GrantedPlane, KernelGrant};
use systemprompt_extension::reserved::ReservedCliPath;

use super::core_id::CoreId;

const fn cli(
    owner: CoreId,
    path: &'static [&'static str],
    grants: &'static [KernelGrant],
    claims: &'static [CommandClaim],
) -> ReservedCliPath {
    ReservedCliPath {
        owner: owner.id(),
        path,
        grants,
        claims,
    }
}

const DATABASE_READS: &[CommandClaim] = &[
    CommandClaim::ReadOnlyRouting,
    CommandClaim::PreservesData,
    CommandClaim::DirectDatabase,
];
const DIRECT_PRESERVING: &[CommandClaim] =
    &[CommandClaim::PreservesData, CommandClaim::DirectDatabase];
const PRESERVING: &[CommandClaim] = &[CommandClaim::PreservesData];

pub(super) const MEMBER_CLI_PATHS: &[ReservedCliPath] = &[
    cli(
        CoreId::AgentHttp,
        &["admin", "agents"],
        &[KernelGrant::ServicesTree, KernelGrant::CallerSession],
        PRESERVING,
    ),
    cli(
        CoreId::AgentHttp,
        &["core", "contexts"],
        &[KernelGrant::CallerSession, KernelGrant::SessionContext],
        PRESERVING,
    ),
    cli(
        CoreId::AgentHttp,
        &["core", "artifacts"],
        &[KernelGrant::CallerSession],
        PRESERVING,
    ),
    cli(
        CoreId::AnalyticsHttp,
        &["analytics"],
        &[KernelGrant::LocalExport, KernelGrant::SkipValidation],
        DATABASE_READS,
    ),
    cli(
        CoreId::AnalyticsHttp,
        &["core", "content", "popular"],
        &[],
        DIRECT_PRESERVING,
    ),
    cli(
        CoreId::ContentHttp,
        &["core", "content"],
        &[],
        DIRECT_PRESERVING,
    ),
    cli(
        CoreId::Cloud,
        &["cloud"],
        &[
            KernelGrant::CloudOperator,
            KernelGrant::BootProfile,
            KernelGrant::ConfigReconcile,
            KernelGrant::TargetAdmission,
        ],
        &[CommandClaim::ReadOnlyRouting, CommandClaim::PreservesData],
    ),
    cli(
        CoreId::MarketplaceHttp,
        &["core", "marketplace"],
        &[KernelGrant::ServicesTree],
        PRESERVING,
    ),
    cli(
        CoreId::MarketplaceHttp,
        &["core", "plugins"],
        &[KernelGrant::ServicesTree],
        &[],
    ),
    cli(
        CoreId::MarketplaceHttp,
        &["core", "services", "validate"],
        &[],
        &[],
    ),
    cli(
        CoreId::MarketplaceHttp,
        &["core", "skills"],
        &[KernelGrant::ServicesTree],
        &[CommandClaim::LocalDatabase, CommandClaim::PreservesData],
    ),
    cli(
        CoreId::FilesHttp,
        &["core", "files"],
        &[],
        DIRECT_PRESERVING,
    ),
    cli(
        CoreId::FilesHttp,
        &["admin", "documents"],
        &[KernelGrant::CallerSession],
        &[],
    ),
    cli(
        CoreId::Issues,
        &["admin", "issues"],
        &[KernelGrant::CallerSession],
        PRESERVING,
    ),
    cli(
        CoreId::McpHttp,
        &["plugins", "mcp"],
        &[KernelGrant::ServicesTree, KernelGrant::CallerSession],
        PRESERVING,
    ),
    cli(
        CoreId::IdentityHttp,
        &["admin", "users"],
        &[KernelGrant::ConfigPlaneWriter(GrantedPlane::Identity)],
        DIRECT_PRESERVING,
    ),
    cli(
        CoreId::IdentityHttp,
        &["admin", "keys"],
        &[KernelGrant::SigningKeys],
        DIRECT_PRESERVING,
    ),
    cli(
        CoreId::IdentityHttp,
        &["admin", "bridge"],
        &[KernelGrant::SigningKeys],
        DIRECT_PRESERVING,
    ),
];
