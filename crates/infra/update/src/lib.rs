//! `systemprompt-update`: self-update for the desktop products.
//!
//! One slice serves every product that updates itself from an instance: the
//! bridge and the harness. An [`UpdateTarget`] names the product, its running
//! version and platform, the feed it asks and where downloads are staged; the
//! caller supplies the HTTP client and how a request is authenticated. The
//! slice asks the feed for the newest build, compares versions, streams the
//! artifact with a progress callback and a cancel flag, refuses it unless its
//! size and SHA-256 match the manifest, and installs it by the target's
//! [`InstallStrategy`]. Product policy (when to check, whether staging is
//! allowed) stays with the product.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod auth;
pub mod download;
mod error;
pub mod feed;
mod fsutil;
pub mod install;
mod phase;
mod platform;
pub mod progress;
pub mod prompt;
pub mod rollout;
pub mod staged;
mod status;
pub mod swap;
mod target;

pub use auth::{Anonymous, BearerAuth, FeedAuth};
pub use download::{download_verified, stream_verified};
pub use error::UpdateError;
pub use feed::{check, fetch_manifest};
pub use install::{AfterInstall, InstallStrategy, relaunch};
pub use phase::UpdatePhase;
pub use progress::{Cancel, DownloadProgress, Watch};
pub use prompt::{
    Deferral, DeferralPolicy, PromptCommand, PromptEvent, PromptState, UpdateInstant, UpdatePrompt,
};
pub use rollout::{
    Admission, AdmissionReason, ReleaseRollout, RolloutBucket, RolloutCheck, RolloutProblem,
};
pub use staged::StagedUpdate;
pub use status::{UpdateStatus, compare, is_newer};
pub use systemprompt_models::bridge::gateway::ReleaseManifest;
pub use target::{Channel, Product, UpdateTarget, platform_slug};
