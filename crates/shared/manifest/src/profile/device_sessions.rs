//! The `device_sessions:` profile block: whether this instance takes the log
//! of a local session published by the device that runs it.
//!
//! Publishing is off unless the operator sets `admit: true`. While it is off
//! every upload is refused as not admitted and no device-reported record is
//! created; a device keeps its session's events in its own journal until the
//! instance admits them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

/// The `device_sessions:` profile block; absent means publishing is off.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct DeviceSessionsProfile {
    #[serde(default)]
    pub admit: bool,
}
