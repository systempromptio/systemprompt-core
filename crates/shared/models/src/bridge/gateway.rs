//! Request and response bodies of the gateway's bridge identity, enrolment,
//! PAT and release-feed endpoints.
//!
//! The gateway serialises these and the bridge deserialises them, so a field
//! renamed here changes both sides at once; a shipped bridge still reads the
//! old shape, which is why fields are only ever added as optional.
//!
//! A refused code exchange (`POST /v1/auth/bridge/session-pat`) is a `401`
//! whose `error_key` says why: [`EXCHANGE_CODE_UNKNOWN`] for a code the
//! instance never issued, [`EXCHANGE_CODE_EXPIRED`] for one it issued that
//! has expired or was already redeemed. Too many attempts are a `429` with
//! `Retry-After`.
//!
//! A device that also wants the person's UI session opens the device-link page
//! with the `person_ui` client's request in the query parameters named by the
//! `DEVICE_LINK_UI_*` constants; the approving page hands them to
//! `issue_device_link_code`, and the redemption then carries `ui_code`. A
//! refresh of that UI session presents the device's PAT in the token-endpoint
//! form field named by [`UI_REFRESH_DEVICE_PAT`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

pub const EXCHANGE_CODE_UNKNOWN: &str = "exchange_code_unknown";
pub const EXCHANGE_CODE_EXPIRED: &str = "exchange_code_expired";

pub const DEVICE_LINK_UI_CLIENT_ID: &str = "ui_client_id";
pub const DEVICE_LINK_UI_REDIRECT_URI: &str = "ui_redirect_uri";
pub const DEVICE_LINK_UI_SCOPE: &str = "ui_scope";
pub const DEVICE_LINK_UI_CODE_CHALLENGE: &str = "ui_code_challenge";
pub const DEVICE_LINK_UI_CODE_CHALLENGE_METHOD: &str = "ui_code_challenge_method";
pub const UI_REFRESH_DEVICE_PAT: &str = "device_pat";

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{DeviceId, TenantId, UserId};

/// Body of `GET /v1/bridge/whoami`.
///
/// The stock gateway fills `user_id`, `email`, `display_name`, `roles` and
/// `attributes`. A white-label identity endpoint may also answer `tenant_id`,
/// `provider` and keys of its own, which the bridge carries through `extra`.
///
/// `attributes` holds the user's values per extension-declared subject
/// dimension (`group`, `project`, ...), keyed by the dimension's rule type. A
/// dimension the user holds no value for is listed with an empty array; the
/// key is omitted when the deployment declares no dimension.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WhoamiResponse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<UserId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tenant_id: Option<TenantId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default)]
    pub roles: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, Vec<String>>,
    // JSON: identity endpoint response — unknown claims kept via `flatten`.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// Body of `POST /v1/bridge/device`: the self-issued device fingerprint the
/// bridge wants enrolled under the authenticated user, plus a display label.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SelfEnrollRequest {
    pub fingerprint: String,
    pub label: String,
}

/// Reply to `POST /v1/bridge/device`: the enrolled device and the
/// `sp_device_` credential that attributes installation feedback to it.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SelfEnrollResponse {
    pub device_id: DeviceId,
    pub consumer_id: UserId,
    pub credential: String,
}

/// Reply to `POST /v1/auth/bridge/session-pat`: the durable PAT minted from a
/// one-time session exchange code.
///
/// `ui_code` is present when the device link was approved for a `person_ui`
/// client: an authorization code that client redeems at the token endpoint
/// with its PKCE verifier.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevicePatResponse {
    pub pat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_code: Option<String>,
}

/// One platform's newest published build, as advertised by
/// `GET /v1/bridge/latest` and `GET /v1/harness/latest`.
///
/// `sha256` and `size`
/// are what the updater must reproduce over the downloaded bytes before it
/// will install them; `notes` is the release's Markdown notes, when the feed
/// carries them; `rollout` is the staged rollout published beside the
/// release, when there is one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseManifest {
    pub version: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rollout: Option<super::rollout::ReleaseRollout>,
}
