//! Staged rollout: which installs receive the release a feed offers.
//!
//! An install's cohort is a stable bucket from its install id, never from the
//! person ([`RolloutBucket`]). The feed's [`ReleaseRollout`] names the
//! organizations that receive the release first, the share of installs that
//! do, and whether the release is held. An install below its instance's floor
//! is always admitted to a release at or above that floor: the floor forces
//! the update, whatever the rollout says ([`decide`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod cohort;
mod eligibility;

pub use cohort::RolloutBucket;
pub use eligibility::{Admission, AdmissionReason, RolloutCheck, decide};
pub use systemprompt_models::bridge::rollout::{
    ROLLOUT_FILE, ROLLOUT_PERCENT_MAX, ReleaseRollout, RolloutProblem,
};
