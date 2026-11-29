//! What a phone script states about signing in and about the instance
//! itself: pairing codes the code exchange refuses and why, how many session
//! mints the personal access token is good for, the appearance the instance
//! declares, and how long the manifest takes to answer.
//!
//! A refused code answers as a real instance does: an expired (or already
//! redeemed) code and a code never issued are `401` with the `error_key`
//! `exchange_code_expired` or `exchange_code_unknown`, and a rate-limited
//! attempt is `429` with `Retry-After` when the script gives one.

use serde::{Deserialize, Serialize};
use systemprompt_models::bridge::instance::InstanceBranding;
use systemprompt_models::bridge::manifest::ThemeMode;

/// Why the code exchange refuses a scripted code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PairingRefusal {
    Expired,
    RateLimited {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        retry_after_secs: Option<u64>,
    },
}

/// A code the code exchange refuses on every attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefusedPairingCode {
    pub code: String,
    pub refusal: PairingRefusal,
}

/// The instance's appearance: the branding discovery and the manifest carry,
/// and the theme the manifest's harness settings name. Without it discovery
/// names the instance `Scripted Instance` and the manifest carries neither.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppearanceScript {
    #[serde(default)]
    pub branding: InstanceBranding,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_mode: Option<ThemeMode>,
}
