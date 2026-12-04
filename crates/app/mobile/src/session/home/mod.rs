//! Home: what the admitted features have to show at a glance, from the
//! harness home machine: the active runs, the pending approvals, the agents
//! and the unread count, as the records each feature surface reports. A part
//! exists only in a build with its feature, and is `None` while it is not
//! admitted or not loaded.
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

#[cfg(feature = "chat")]
use crate::agents::AgentProfile;
use crate::features::FeaturePhase;
use systemprompt_identifiers::PhoneFeatureId;
#[cfg(feature = "approvals")]
use systemprompt_models::sessions::ApprovalView;
#[cfg(feature = "runs")]
use systemprompt_models::sessions::SessionSummary;

/// Home's state. `None` means the part's feature is absent or has not
/// loaded.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HomeSnapshot {
    pub phase: FeaturePhase,
    pub admitted: Vec<PhoneFeatureId>,
    pub disabled: Vec<PhoneFeatureId>,
    #[cfg(feature = "runs")]
    pub active_runs: Option<Vec<SessionSummary>>,
    #[cfg(feature = "approvals")]
    pub pending_approvals: Option<Vec<ApprovalView>>,
    #[cfg(feature = "chat")]
    pub agents: Option<Vec<AgentProfile>>,
    #[cfg(feature = "inbox")]
    pub unread: Option<i64>,
}

/// Receives every home state, the current one first, on a runtime worker
/// thread. It hands the state to the UI thread and returns.
#[uniffi::export(with_foreign)]
pub trait HomeListener: Send + Sync {
    fn changed(&self, state: HomeSnapshot);
}
