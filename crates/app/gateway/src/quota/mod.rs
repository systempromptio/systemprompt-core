//! Gateway quota windows: admission reservation, settlement and decisions.
//!
//! Admission reserves one request plus an estimate of the request's tokens and
//! cost in every window (see `reserve`), so in-flight spend counts against
//! the ceilings; the audit settles the reservation to the audited usage on
//! completion and releases it on failure. A request whose `max_tokens` alone
//! breaches a cost or output-token ceiling is admitted with the output the
//! window still affords (see `afford`). Subject-resolution faults follow the
//! configured `QuotaFaultMode`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod afford;
mod decision;
mod distinct;
mod estimate;
mod reserve;
mod settle;
mod subject;

pub use afford::{MIN_OUTPUT_TOKENS, afforded};
pub use decision::{QuotaDecision, QuotaDetail, QuotaDimension};
pub use estimate::{QuotaEstimate, estimate, input_tokens_for_bytes};
pub use reserve::{
    QuotaReservation, QuotaSubjects, QuotaUsage, ReserveOutcome, ReserveParams, ReservedWindow,
    precheck_and_reserve,
};
pub use settle::{CostFloor, release, revoke, settle, settle_unmetered};

use crate::policies::QuotaWindow;

/// The outcome of a settlement write.
///
/// `Faulted` means spend for this request was not counted against any ceiling.
#[derive(Debug)]
pub enum AccountingOutcome {
    Counted,
    Faulted { message: String },
}
