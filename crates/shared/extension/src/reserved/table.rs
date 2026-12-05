//! The sealed reservation table the composition hands the kernel: every row
//! a core member holds, beside the kernel's own rows.
//!
//! The composition writes the member rows ([`ReservationParts`]), the
//! provider of each core-only type among them, and builds the table through
//! a hidden constructor; the admission handoff carries it, and the kernel
//! checks it ([`Reservations::checked`]) and inserts it sealed into the
//! extension state before any member's code runs, so a conferral read
//! re-checks its row against it, and a provided-value mount condition is
//! answered from the conferral row it binds. Every path, shape and CLI read
//! yields the kernel's rows first; conferral rows, the kernel's own sealed-seed
//! rows included, are the composition's. [`Reservations::default`] is the
//! kernel's rows alone, which reserves only kernel paths and confers nothing.
//!
//! The table is whatever the composition root hands over: a binary that builds
//! its own handoff carries its own table, and the kernel's re-check binds it
//! only to that table. Forging one needs the composition root; a library
//! extension cannot reach it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_provider_contracts::{Dependencies, DependencyProvider};

use super::{
    ConditionRow, ConferralName, CoreOnlyType, GatewayPrefix, InstallConferral, InstallProvider,
    KERNEL_CLI_PATHS, KERNEL_CORE_ONLY_TYPES, KERNEL_OWNER, KERNEL_PATHS, KERNEL_SHAPES,
    PrivilegedShape, ReservedCliPath, ReservedPath, SealedConferral,
};
use crate::cli::KernelGrant;
use crate::router::ProvidedValue;

/// Why a handed-over reservation table is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReservationError {
    #[error("conferral row {0} is listed twice")]
    DuplicateConferralRow(&'static str),
    #[error("conferral row {row} names {id}, which is not a core member id")]
    ConferralOwnerNotCore { row: &'static str, id: &'static str },
    #[error("conferral row {0} names its provider as its holder")]
    ConferralSelfHeld(&'static str),
    #[error("gateway prefix {prefix} names {id}, which is not a core member id")]
    GatewayPrefixOwnerNotCore {
        prefix: &'static str,
        id: &'static str,
    },
    #[error("mount condition {0:?} is bound to no sealed conferral row, or more than once")]
    UnboundCondition(ProvidedValue),
    #[error("core-only type {0} is listed twice")]
    DuplicateCoreOnlyType(&'static str),
    #[error("core-only row {0} names a type the kernel does not list as core-only")]
    UnlistedCoreOnlyType(&'static str),
    #[error("core-only type {ty} names {id}, which is not a core member id")]
    CoreOnlyProviderNotCore { ty: &'static str, id: &'static str },
}

/// The member rows the composition hands the kernel.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, Default)]
pub struct ReservationParts {
    pub paths: &'static [ReservedPath],
    pub shapes: &'static [PrivilegedShape],
    pub cli: &'static [ReservedCliPath],
    pub gateway_prefixes: &'static [GatewayPrefix],
    pub conferrals: &'static [SealedConferral],
    pub core_only: &'static [CoreOnlyType],
    pub install_providers: &'static [InstallProvider],
    pub core_ids: &'static [&'static str],
    pub condition_rows: &'static [ConditionRow],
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

    pub fn checked(self) -> Result<Self, ReservationError> {
        let rows = self.parts.conferrals;
        for (index, entry) in rows.iter().enumerate() {
            if rows[..index].iter().any(|earlier| earlier.row == entry.row) {
                return Err(ReservationError::DuplicateConferralRow(entry.row));
            }
            if entry.provider == entry.holder {
                return Err(ReservationError::ConferralSelfHeld(entry.row));
            }
            if let Some(id) = [entry.provider, entry.holder]
                .into_iter()
                .find(|id| !self.is_core_id(id))
            {
                return Err(ReservationError::ConferralOwnerNotCore { row: entry.row, id });
            }
        }
        if let Some(row) = self
            .parts
            .gateway_prefixes
            .iter()
            .find(|row| !self.is_core_id(row.owner))
        {
            return Err(ReservationError::GatewayPrefixOwnerNotCore {
                prefix: row.prefix,
                id: row.owner,
            });
        }
        let bindings = self.parts.condition_rows;
        if let Some((_, binding)) = bindings.iter().enumerate().find(|(index, binding)| {
            self.conferral(binding.row).is_none()
                || bindings[..*index]
                    .iter()
                    .any(|earlier| earlier.value == binding.value)
        }) {
            return Err(ReservationError::UnboundCondition(binding.value));
        }
        self.checked_core_only()?;
        Ok(self)
    }

    fn checked_core_only(self) -> Result<(), ReservationError> {
        let rows = self.parts.core_only;
        for (index, row) in rows.iter().enumerate() {
            if !KERNEL_CORE_ONLY_TYPES.contains(&row.type_id) {
                return Err(ReservationError::UnlistedCoreOnlyType((row.type_name)()));
            }
            if rows[..index]
                .iter()
                .any(|earlier| earlier.type_id == row.type_id)
            {
                return Err(ReservationError::DuplicateCoreOnlyType((row.type_name)()));
            }
            if !self.is_core_id(row.provider) {
                return Err(ReservationError::CoreOnlyProviderNotCore {
                    ty: (row.type_name)(),
                    id: row.provider,
                });
            }
        }
        Ok(())
    }

    pub fn core_only(self) -> impl Iterator<Item = &'static CoreOnlyType> {
        self.parts.core_only.iter()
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

    pub fn gateway_prefixes(self) -> impl Iterator<Item = &'static GatewayPrefix> {
        self.parts.gateway_prefixes.iter()
    }

    #[must_use]
    pub fn gateway_prefix_owner(self, prefix: &str) -> Option<&'static str> {
        self.parts
            .gateway_prefixes
            .iter()
            .find(|row| row.prefix == prefix)
            .map(|row| row.owner)
    }

    pub fn conferrals(self) -> impl Iterator<Item = &'static SealedConferral> {
        self.parts.conferrals.iter()
    }

    #[must_use]
    pub fn conferral(self, row: &str) -> Option<&'static SealedConferral> {
        self.parts.conferrals.iter().find(|entry| entry.row == row)
    }

    pub fn condition_rows(self) -> impl Iterator<Item = &'static ConditionRow> {
        self.parts.condition_rows.iter()
    }

    #[must_use]
    pub fn provided_row(self, value: ProvidedValue) -> Option<&'static SealedConferral> {
        self.parts
            .condition_rows
            .iter()
            .find(|binding| binding.value == value)
            .and_then(|binding| self.conferral(binding.row))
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
