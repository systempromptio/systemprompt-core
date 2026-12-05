//! The sealed reservation table the composition hands the kernel: every row
//! a core member holds, beside the kernel's own rows.
//!
//! The composition writes the member rows ([`ReservationParts`]) and builds
//! the table through a hidden constructor; the admission handoff carries it,
//! and the kernel inserts it sealed into the extension state before any
//! member's code runs, so a conferral read re-checks its row against it. Every
//! read of the table yields the kernel's rows first: a table carries them
//! whatever its parts hold. [`Reservations::default`] is the kernel's rows
//! alone, which reserves only kernel paths and confers nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_provider_contracts::{Dependencies, DependencyProvider};

use super::{
    ConferralName, InstallConferral, InstallProvider, KERNEL_CLI_PATHS, KERNEL_OWNER, KERNEL_PATHS,
    KERNEL_SHAPES, PrivilegedShape, ReservedCliPath, ReservedPath, SealedConferral,
};
use crate::cli::KernelGrant;

/// The member rows the composition hands the kernel.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, Default)]
pub struct ReservationParts {
    pub paths: &'static [ReservedPath],
    pub shapes: &'static [PrivilegedShape],
    pub cli: &'static [ReservedCliPath],
    pub conferrals: &'static [SealedConferral],
    pub install_providers: &'static [InstallProvider],
    pub core_ids: &'static [&'static str],
}

/// The reservations of one composition: the kernel's rows and every row the
/// composition wrote for its core members.
#[derive(Debug, Clone, Copy, Default)]
pub struct Reservations {
    parts: ReservationParts,
}

impl Reservations {
    #[doc(hidden)]
    #[must_use]
    pub const fn __from_facade(parts: ReservationParts) -> Self {
        Self { parts }
    }

    pub fn paths(self) -> impl Iterator<Item = &'static ReservedPath> {
        KERNEL_PATHS.iter().chain(self.parts.paths)
    }

    pub fn shapes(self) -> impl Iterator<Item = &'static PrivilegedShape> {
        KERNEL_SHAPES.iter().chain(self.parts.shapes)
    }

    pub fn cli(self) -> impl Iterator<Item = &'static ReservedCliPath> {
        KERNEL_CLI_PATHS.iter().chain(self.parts.cli)
    }

    pub fn conferrals(self) -> impl Iterator<Item = &'static SealedConferral> {
        self.parts.conferrals.iter()
    }

    #[must_use]
    pub fn conferral(self, row: &str) -> Option<&'static SealedConferral> {
        self.parts.conferrals.iter().find(|entry| entry.row == row)
    }

    #[must_use]
    pub fn holder_of(self, row: ConferralName) -> Option<&'static str> {
        self.conferral(row.as_str()).map(|entry| entry.holder)
    }

    #[must_use]
    pub fn conferral_admits(self, row: &str, provider: &str, holder: &str) -> bool {
        self.conferral(row)
            .is_some_and(|entry| entry.provider == provider && entry.holder == holder)
    }

    #[must_use]
    pub fn install_provider(self, row: InstallConferral) -> Option<&'static str> {
        if row.kernel_issued() {
            return Some(KERNEL_OWNER);
        }
        self.parts
            .install_providers
            .iter()
            .find(|entry| entry.row == row)
            .map(|entry| entry.provider)
    }

    #[must_use]
    pub fn is_core_id(self, id: &str) -> bool {
        id == KERNEL_OWNER || self.parts.core_ids.contains(&id)
    }

    #[must_use]
    pub fn cli_grants(self, owner: &str, grant: KernelGrant) -> bool {
        self.cli()
            .any(|reserved| reserved.owner == owner && reserved.grants.contains(&grant))
    }

    #[must_use]
    pub fn admits_in(state: &Dependencies, row: &str, provider: &str, holder: &str) -> bool {
        Self::sealed_in(state).is_some_and(|table| table.conferral_admits(row, provider, holder))
    }

    #[must_use]
    pub fn sealed_in(state: &Dependencies) -> Option<Self> {
        let from_host = state.is_sealed::<Self>()
            && matches!(state.provider_of::<Self>(), Some(DependencyProvider::Host));
        from_host.then(|| state.find::<Self>().copied()).flatten()
    }
}
