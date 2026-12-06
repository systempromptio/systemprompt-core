//! The reservation mechanism and the kernel's own rows.
//!
//! The rows are the reserved paths, the built-in gateway prefixes (the
//! composition writes the member that holds each), the core-only types
//! ([`KERNEL_CORE_ONLY_TYPES`]; the composition writes the one member that
//! may provide each), the kernel's CLI paths and privileged shape, the
//! conferral vocabulary and the host-sealed seeds an install may read.
//!
//! A reservation row names its holder by extension id. The kernel's own rows
//! are held by [`KERNEL_OWNER`] and live here; every row a core member holds
//! is written by the composition and handed to the kernel inside the
//! admission handoff as one sealed [`Reservations`] table, which also carries
//! the kernel's rows, so no table here names a member. The rows hold whether
//! or not their owner is composed: the composition keeps every core member's
//! rows in every build. The composition admits a member's routes and commands
//! against the table, and the API mount and CLI registry re-check every
//! admitted entry that uses a privilege against the same table.
//!
//! Re-check, run on every admitted route set, gateway route and command that
//! uses a privilege:
//! 1. a privileged shape or reserved CLI path of the table matches it exactly
//!    (base, group, allowance, shape, routes);
//! 2. its owner's extension id equals that row's owner;
//! 3. no extension id holds privileged entries under two different owners.
//!
//! A row nested in another owner's namespace (the kernel's or a member's) is
//! bounded ([`nested_rows_are_bounded`], checked at compile time over the
//! kernel's rows here and over the whole table by the composition).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::any::TypeId;

pub use http::Method;
use systemprompt_models::auth::DynTokenRevocations;
use systemprompt_models::modules::ApiPaths;

#[cfg(feature = "router")]
use crate::router::{DynDocumentsKernel, DynGatewayOperations};

mod cli;
mod conferrals;
mod install_seeds;
mod nesting;
mod shapes;
mod table;

pub use cli::{KERNEL_CLI_PATHS, ReservedCliPath};
pub use conferrals::{
    AGENT_PROXY_ROW, ConditionRow, ConferralName, HELD_CALL_LEDGER_ROW, INSTALL_CONFERRALS,
    InstallConferral, InstallProvider, MCP_PROXY_ROW, OWNER_REASSIGNMENTS_ROW,
    SERVICES_REFRESH_ROW, SIGNING_KEYS_ROW, SealedConferral, TOKEN_AUTHORITY_ROW,
};
pub use install_seeds::{INSTALL_SEEDS, InstallSeed, install_reads};
pub use nesting::{nested_rows_are_bounded, nested_under_another_owner};
pub use shapes::{AGENTS_RATE, KERNEL_SHAPES, PrivilegedShape, RoutePin};
pub use table::{ReservationError, ReservationParts, Reservations};

pub const WEB_ROOT_BASE_PATH: &str = "/";

pub const KERNEL_OWNER: &str = "kernel";

pub const KERNEL_CORE_ONLY_TYPES: &[TypeId] = &[
    TypeId::of::<DynTokenRevocations>(),
    #[cfg(feature = "router")]
    TypeId::of::<DynGatewayOperations>(),
    #[cfg(feature = "router")]
    TypeId::of::<DynDocumentsKernel>(),
];

/// A built-in gateway prefix and the core member that holds it; the
/// composition writes one row per prefix of [`BUILTIN_GATEWAY_PREFIXES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GatewayPrefix {
    pub owner: &'static str,
    pub prefix: &'static str,
}

impl GatewayPrefix {
    #[must_use]
    pub const fn new(owner: &'static str, prefix: &'static str) -> Self {
        Self { owner, prefix }
    }
}

/// A type of [`KERNEL_CORE_ONLY_TYPES`] and the one core member that may
/// provide or build it in a slot; the composition writes one row per type.
#[derive(Debug, Clone, Copy)]
pub struct CoreOnlyType {
    pub type_id: TypeId,
    pub type_name: fn() -> &'static str,
    pub provider: &'static str,
}

impl CoreOnlyType {
    #[must_use]
    pub const fn of<T: ?Sized + 'static>(provider: &'static str) -> Self {
        Self {
            type_id: TypeId::of::<T>(),
            type_name: std::any::type_name::<T>,
            provider,
        }
    }
}

/// How far a [`ReservedPath`] extends.
///
/// `Prefix` holds every path whose text
/// starts with it (so `/api/v1/contentx` is held with `/api/v1/content`),
/// `Subtree` the path and every path below it segment by segment, `Exact`
/// the path alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReservedReach {
    Prefix,
    Subtree,
    Exact,
}

/// A path only its owner may route, whether or not that owner is composed.
///
/// The owner is an extension id: [`KERNEL_OWNER`] for the kernel's own rows,
/// a core member's id for a row the composition writes. A nested entry
/// (`/api/v1/admin/notifications` inside `/api/v1/admin`) is held by its own
/// owner; the enclosing owner keeps the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReservedPath {
    pub owner: &'static str,
    pub path: &'static str,
    pub reach: ReservedReach,
}

impl ReservedPath {
    #[must_use]
    pub const fn prefix(owner: &'static str, path: &'static str) -> Self {
        Self {
            owner,
            path,
            reach: ReservedReach::Prefix,
        }
    }

    #[must_use]
    pub const fn subtree(owner: &'static str, path: &'static str) -> Self {
        Self {
            owner,
            path,
            reach: ReservedReach::Subtree,
        }
    }

    #[must_use]
    pub const fn exact(owner: &'static str, path: &'static str) -> Self {
        Self {
            owner,
            path,
            reach: ReservedReach::Exact,
        }
    }
}

const fn kernel(path: &'static str, reach: ReservedReach) -> ReservedPath {
    ReservedPath {
        owner: KERNEL_OWNER,
        path,
        reach,
    }
}

pub const KERNEL_PATHS: &[ReservedPath] = &[
    kernel(ApiPaths::DISCOVERY, ReservedReach::Exact),
    kernel(ApiPaths::AUTH_ME, ReservedReach::Exact),
    kernel(ApiPaths::META_BASE, ReservedReach::Prefix),
    kernel(ApiPaths::LEGACY_OAUTH_BASE, ReservedReach::Prefix),
    kernel(ApiPaths::LEGACY_USERS_BASE, ReservedReach::Prefix),
    kernel(ApiPaths::AGENTS_BASE, ReservedReach::Prefix),
    kernel(ApiPaths::MCP_BASE, ReservedReach::Prefix),
    kernel(ApiPaths::LEGACY_FILES_BASE, ReservedReach::Prefix),
    kernel(ApiPaths::SCHEDULER_BASE, ReservedReach::Prefix),
    kernel(ApiPaths::CORE_BASE, ReservedReach::Prefix),
    kernel(ApiPaths::ADMIN_BASE, ReservedReach::Prefix),
    kernel(ApiPaths::INTERNAL_BASE, ReservedReach::Prefix),
    kernel(ApiPaths::HEALTH, ReservedReach::Prefix),
    kernel(ApiPaths::GATEWAY_BASE, ReservedReach::Subtree),
    kernel(ApiPaths::WELLKNOWN_BASE, ReservedReach::Prefix),
    kernel(WEB_ROOT_BASE_PATH, ReservedReach::Exact),
    kernel(ApiPaths::HEALTH_ROOT, ReservedReach::Exact),
    kernel(ApiPaths::LIVEZ, ReservedReach::Exact),
    kernel(ApiPaths::READYZ, ReservedReach::Exact),
];

pub const BUILTIN_GATEWAY_PREFIXES: &[&str; 33] = &[
    "/",
    "/models",
    "/messages",
    "/responses",
    "/chat/completions",
    "/me/provider-credentials",
    "/otel",
    "/auth/bridge/pat",
    "/auth/bridge/session",
    "/auth/bridge/session-pat",
    "/auth/bridge/oauth-client",
    "/auth/bridge/capabilities",
    "/bridge/pubkey",
    "/bridge/profile",
    "/bridge/whoami",
    "/bridge/manifest",
    "/bridge/plugins",
    "/bridge/device",
    "/bridge/heartbeat",
    "/bridge/stream",
    "/bridge/latest",
    "/bridge/download",
    "/harness/latest",
    "/harness/download",
    "/bridge/drive/manifest",
    "/bridge/drive/changes",
    "/bridge/drive/blob",
    "/bridge/drive/commit",
    "/bridge/drive/presence",
    "/bridge/drive/proposals",
    "/bridge/drive/trash",
    "/bridge/drive/move",
    "/bridge/drive/token",
];
