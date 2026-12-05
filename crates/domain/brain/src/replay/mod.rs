//! Replay: re-running the capture pipeline over a window of past events
//! on supplied declarations, as an explicit dry run with a diff.
//!
//! [`ReplayService::dry_run`] reads the events its [`ReplayScope`] owns
//! through `OutboxConsumer::replay_window` (the brain never reads the outbox
//! table), processes each on a transaction that is rolled back, and reports
//! what the facts would have become (`ReplayReport`). A proposal replay runs
//! the window twice, on the live declarations and on the declarations
//! [`overlay()`] leaves with the proposal applied, and stores the pair and
//! their difference on the proposal; nothing a replay computes is kept
//! otherwise.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod budget;
pub mod diff;
pub mod overlay;
mod run;
mod store;

pub use budget::CountingModel;
pub use diff::{FactState, classify, tally};
pub use overlay::overlay;
pub use run::{DryRun, ProposalReplay, ReplayScope, ReplayService};
pub use store::ReplayRepository;
