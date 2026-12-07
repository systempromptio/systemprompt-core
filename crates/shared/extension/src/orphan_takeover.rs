//! Tables a member takes over from a member the binary no longer compiles.
//!
//! A table's ownership record names the member that created it, and only that
//! member can release it. Once a member's code is removed from the binary its
//! records, and the tables they name, would stay forever. A member declares an
//! [`OrphanTableTakeover`] in `contribute` to end that: at install, under the
//! bootstrap lock, the installer drops the table and deletes its records, but
//! only when the table is recorded to exactly the declared former owner, that
//! owner is compiled into the binary in no form (admitted, disabled or
//! withheld), the record's standing is not above the declaring member's, no
//! member of the composition declares the table, and the table is neither a
//! kernel ledger nor a security table. Anything else is refused. A table with
//! no record is left alone, so the declaration is a no-op once applied and on
//! a fresh database.
//!
//! ```ignore
//! c.orphan_table_takeover(OrphanTableTakeover {
//!     table: "legacy_payments",
//!     former_owner: "payments",
//! });
//! ```
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// A table recorded to a member that is no longer compiled into the binary,
/// which the declaring member asks the installer to drop with its records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrphanTableTakeover {
    pub table: &'static str,
    pub former_owner: &'static str,
}
