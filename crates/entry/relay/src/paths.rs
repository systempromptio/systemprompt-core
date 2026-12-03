//! The relay route paths.
//!
//! Every route is relative to [`RELAY_BASE`], so the server mounts and the
//! clients fill the same strings. The relay sits under `/api/` on purpose:
//! the site session middleware would otherwise record each socket and claim.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::modules::ApiPaths;

pub const RELAY_BASE: &str = ApiPaths::RELAY_BASE;

pub const DESKTOP_SOCKET: &str = "/desktop";
pub const DEVICE_SOCKET: &str = "/device";
pub const PAIRINGS: &str = "/pairings";
pub const PAIRING_CLAIM: &str = "/pairings/claim";
pub const DEVICES: &str = "/devices";
pub const DEVICE: &str = "/devices/{device_id}";

pub const MOBILE_DISCOVERY: &str = "/mobile/discovery";
pub const MOBILE_AUTHORIZE: &str = "/mobile/authorize";
pub const MOBILE_DECISION: &str = "/mobile/authorize/decision";
pub const MOBILE_TOKEN: &str = "/mobile/token";
pub const MOBILE_REFRESH: &str = "/mobile/refresh";
pub const MOBILE_SESSION: &str = "/mobile/session";
pub const MOBILE_REVOKE: &str = "/mobile/revoke";

pub const PEER_HEADER: &str = "x-relay-peer";

#[must_use]
pub fn full(path: &str) -> String {
    format!("{RELAY_BASE}{path}")
}
