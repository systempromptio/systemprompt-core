//! Home: what the admitted features have to show at a glance, from the
//! harness home machine. Home lists the identities of what it shows (the
//! active runs, the pending approvals, the agents) and the unread count; each
//! record is drawn from its feature's own surface. A part whose feature is
//! not compiled in or not admitted is absent.
//!
//! A build with none of chat, runs, approvals or inbox has no home machine;
//! its home reports the admitted features and nothing else.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(not(any(
    feature = "chat",
    feature = "runs",
    feature = "approvals",
    feature = "inbox"
)))]
mod absent;
#[cfg(any(
    feature = "chat",
    feature = "runs",
    feature = "approvals",
    feature = "inbox"
))]
mod compiled;

#[cfg(not(any(
    feature = "chat",
    feature = "runs",
    feature = "approvals",
    feature = "inbox"
)))]
pub use absent::Home;
#[cfg(any(
    feature = "chat",
    feature = "runs",
    feature = "approvals",
    feature = "inbox"
))]
pub use compiled::Home;

use systemprompt_identifiers::{CallId, ContextId};

use crate::app::{AdmittedFeature, ClientPhase};

/// Home's state. `None` means the part's feature is absent or has not
/// loaded.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HomeSnapshot {
    pub phase: ClientPhase,
    pub admitted: Vec<AdmittedFeature>,
    pub disabled: Vec<AdmittedFeature>,
    pub active_runs: Option<Vec<ContextId>>,
    pub pending_approvals: Option<Vec<CallId>>,
    pub agents: Option<Vec<String>>,
    pub unread: Option<i64>,
}

/// Receives every home state, the current one first, on a runtime worker
/// thread. It hands the state to the UI thread and returns.
#[uniffi::export(with_foreign)]
pub trait HomeListener: Send + Sync {
    fn changed(&self, state: HomeSnapshot);
}
