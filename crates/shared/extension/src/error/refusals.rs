//! Typed reasons the schema installer refuses a member's declaration over a
//! table: an owner reassignment or purge target, or an orphan takeover.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ExtensionId;
use thiserror::Error;

/// Why the catalog refuses a member's owner reassignment or purge target.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReassignmentRefusal {
    #[error("it is a security table, whose rows die with the source user")]
    SecurityTable,
    #[error("no such table is in the catalog")]
    AbsentTable,
    #[error("the catalog records the table to member '{0}'")]
    RecordedToPeer(ExtensionId),
    #[error("column '{column}' is not a column of the live table")]
    AbsentColumn { column: String },
}

/// Why the install refuses a member's orphan table takeover.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OrphanTakeoverRefusal {
    #[error("the table name is not a plain identifier")]
    InvalidName,
    #[error("it is a kernel ledger")]
    KernelLedger,
    #[error("it is a security table")]
    SecurityTable,
    #[error("the record names another owner than the declared former owner")]
    OwnerMismatch,
    #[error("the install was not told which members this binary compiles")]
    RegistryUnknown,
    #[error("the recorded owner is compiled into this binary, admitted or not")]
    OwnerCompiled,
    #[error("the record carries core standing and the declaring member install standing")]
    CoreRecord,
    #[error("member '{0}' of the composition declares the table")]
    DeclaredBy(ExtensionId),
    #[error("the SQL of member '{0}' cannot be read, so its tables are unknown")]
    Unreadable(ExtensionId),
}
